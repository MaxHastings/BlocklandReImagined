//! One authoritative tool inventory shared by core building tools and weapons.
use super::*;
use bri_weapons::{ActorId, CORE_TOOLS, Pack, WeaponsWorld};

pub const TOOL_SLOTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolInventory {
    pub slots: Vec<Option<String>>,
    pub selected: Option<usize>,
}
impl Default for ToolInventory {
    fn default() -> Self {
        Self {
            slots: CORE_TOOLS[..3]
                .iter()
                .map(|id| Some((*id).into()))
                .chain([None, None])
                .collect(),
            selected: None,
        }
    }
}
impl ToolInventory {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.slots.len() == TOOL_SLOTS, "Invalid tool slot count");
        for item in self.slots.iter().flatten() {
            ensure!(
                bri_package::id::is_content_ref(item, Some("weapon")),
                "Invalid inventory item"
            );
        }
        ensure!(
            self.selected
                .is_none_or(|slot| self.slots.get(slot).is_some_and(Option::is_some)),
            "Selected empty tool slot"
        );
        Ok(())
    }
}

pub(super) fn core_runtime() -> WeaponsWorld {
    WeaponsWorld::new(Pack {
        effects: Default::default(),
        schema_version: bri_weapons::SCHEMA,
        id: "core-tools".into(),
        items: BTreeMap::new(),
        images: BTreeMap::new(),
        projectiles: BTreeMap::new(),
        external_projectiles: Default::default(),
        damage_types: BTreeMap::new(),
        explosions: BTreeMap::new(),
        sounds: Default::default(),
        definitions: Vec::new(),
        resources: Vec::new(),
        diagnostics: Vec::new(),
        bindings: vec![],
    })
    .expect("Static core tool definitions are valid")
}

impl Session {
    /// Trusted host entry point; network callers go through sequenced commands.
    /// Switching equipment revokes any dialog capability granted by a prior hit.
    /// v20's sports package: using a tool drops a held ball, while putting
    /// tools away (`serverCmdUnUseTool`) keeps it in hand.
    pub fn equip_tool(&mut self, owner: OwnerId, slot: Option<usize>) -> Result<()> {
        ensure!(self.peers.contains_key(&owner), "Unknown connection");
        if slot.is_none() && self.weapons.holds_ball(ActorId(owner)) {
            return Ok(());
        }
        if slot.is_some() {
            self.weapons.drop_ball(ActorId(owner))?;
        }
        let previous = self
            .weapons
            .actor(ActorId(owner))
            .context("Missing inventory")?
            .selected;
        // A `paint_tint` tool comes out in the colour last picked.
        let spray = self.peers[&owner].current_color;
        self.weapons.set_spray_color(ActorId(owner), spray)?;
        self.weapons.equip(ActorId(owner), slot)?;
        self.reconcile_animation_bindings();
        if previous != slot {
            self.peers.get_mut(&owner).unwrap().inspection = None;
        }
        // Choosing a brick puts tools away; the brick stays in hand whichever
        // of the two requests lands first.
        if slot.is_none() && self.brick_equipped(owner) {
            self.hold_brick(owner)?;
        }
        Ok(())
    }
    /// Called during host setup, before accepting connections. Item grants are
    /// internal authority operations; there is deliberately no remote Give command.
    pub fn set_weapon_pack(&mut self, pack: Pack) -> Result<()> {
        ensure!(
            self.peers.is_empty() && self.departed.is_empty(),
            "Cannot replace live item definitions"
        );
        let catalog = super::combat::catalog(&pack);
        let authored = Arc::new(pack.clone());
        let mut weapons = WeaponsWorld::new(pack)?;
        ensure!(
            self.item_spawners
                .bounds
                .keys()
                .all(|id| weapons.contains_item(id)),
            "Weapon pack invalidates item physics catalog"
        );
        ensure!(
            self.spawn_loadout
                .slots
                .iter()
                .flatten()
                .all(|id| weapons.contains_item(id)),
            "Weapon pack invalidates spawn loadout"
        );
        weapons.tick = self.simulation.state().tick;
        self.weapons = weapons;
        self.authored_weapons = authored;
        self.weapon_values.clear();
        self.minigames = super::combat::new_world(catalog, &self.archetypes);
        self.refresh_event_bindings()?;
        self.start_weapon_settings();
        Ok(())
    }

    pub(super) fn spawn_inventory(&mut self, owner: OwnerId) -> Result<()> {
        let actor = ActorId(owner);
        self.weapons.add_actor(actor, TOOL_SLOTS)?;
        for (slot, item) in self.spawn_loadout.slots.iter().enumerate() {
            if let Some(item) = item {
                self.weapons.give_at(actor, slot, item)?;
            }
        }
        self.new_animation_life(owner)?;
        Ok(())
    }

    /// Read-only cumulative command-event admission view for tests and
    /// required-prefix planning.
    #[doc(hidden)]
    pub fn command_event_budget_remaining(&self) -> usize {
        self.weapons.command_event_budget_remaining()
    }

    #[doc(hidden)]
    pub fn selected_take_event_count(&self, owner: OwnerId, slot: usize) -> usize {
        self.weapons.selected_take_event_count(ActorId(owner), slot)
    }

    pub fn tool_inventories(&self) -> BTreeMap<OwnerId, ToolInventory> {
        self.peers
            .keys()
            .filter_map(|owner| {
                self.weapons.actor(ActorId(*owner)).map(|actor| {
                    (
                        *owner,
                        ToolInventory {
                            slots: actor.inventory.clone(),
                            selected: actor.selected,
                        },
                    )
                })
            })
            .collect()
    }

    pub fn give_item(&mut self, owner: OwnerId, item: &str) -> Result<usize> {
        ensure!(self.peers.contains_key(&owner), "Unknown connection");
        self.weapons.give(ActorId(owner), item)
    }

    /// `set_tools`: `tools` in `owner`'s slots, as a loadout is put in
    /// (`forceEquip` for each slot); an item the server lacks leaves its
    /// slot empty.
    pub(super) fn package_set_tools(
        &mut self,
        owner: OwnerId,
        tools: Vec<Option<String>>,
    ) -> Result<()> {
        ensure!(self.is_alive(owner), "Only living players carry tools");
        let slots = self
            .weapons
            .actor(ActorId(owner))
            .context("Unknown connection")?
            .inventory
            .len();
        let tools: Vec<Option<String>> = (0..slots)
            .map(|i| {
                tools
                    .get(i)
                    .cloned()
                    .flatten()
                    .filter(|id| self.weapons.contains_item(id))
            })
            .collect();
        self.weapons.set_inventory(ActorId(owner), &tools)?;
        if self.brick_equipped(owner) {
            // As a new loadout: empty hands, the brick still picked.
            self.hold_brick(owner)?;
        }
        if let Some(peer) = self.peers.get_mut(&owner) {
            peer.inspection = None;
        }
        Ok(())
    }

    /// Host configuration boundary for subsequent minigame loadout binding.
    /// The default remains the original three tools, never an implicit weapon.
    pub fn set_spawn_loadout(&mut self, loadout: ToolInventory) -> Result<()> {
        ensure!(
            self.peers.is_empty() && self.departed.is_empty(),
            "Cannot replace a live spawn loadout"
        );
        loadout.validate()?;
        ensure!(
            loadout.selected.is_none()
                && loadout
                    .slots
                    .iter()
                    .flatten()
                    .all(|id| self.weapons.contains_item(id)),
            "Invalid spawn loadout"
        );
        self.spawn_loadout = loadout;
        Ok(())
    }
}

/// Refuses unless the selected tool's image runs the host mechanism `tool`.
pub(super) fn require_host_tool(
    weapons: &WeaponsWorld,
    owner: OwnerId,
    tool: bri_weapons::HostTool,
) -> Result<()> {
    let actor = weapons.actor(ActorId(owner)).context("Missing inventory")?;
    let image = actor
        .selected
        .and_then(|slot| actor.inventory.get(slot))
        .and_then(Option::as_deref)
        .and_then(|item| weapons.pack.items.get(item))
        .and_then(|item| weapons.pack.images.get(&item.image));
    ensure!(
        image.and_then(bri_weapons::host_tool) == Some(tool),
        "Required tool is not equipped"
    );
    Ok(())
}
