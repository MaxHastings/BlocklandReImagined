//! Contact-driven host pickups. No remote position or Pickup command exists.
use super::packages::Pickup;
use super::*;
use bri_weapons::{ActorId, ItemBounds};
/// `MsgItemPickup`'s client `ItemPickup` sound, heard on picking up and on
/// dropping a tool; loadouts fill slots silently.
const ITEM_SOUND: &str = "ItemPickup";
/// Item_Sports ball shapes are about 0.36 units in radius.
const BALL_RADIUS: f32 = 0.36;
impl Session {
    /// Native authored DTS bounds converted offline; immutable during a session.
    /// Prepare all static objects before publishing any new catalog/state.
    ///
    /// Every item this server has gets a box: one its content gave none (an
    /// Add-On item imported without item physics, a core tool) takes
    /// [`ItemBounds::FALLBACK`], so no wrench item spawn, build load, drop
    /// or pickup refuses an item over a gap in its presentation.
    pub fn set_item_bounds(&mut self, mut bounds: BTreeMap<String, ItemBounds>) -> Result<()> {
        ensure!(
            self.peers.is_empty() && self.departed.is_empty(),
            "Cannot replace live item bounds"
        );
        ensure!(bounds.len() <= 1024, "Item bounds catalog budget");
        for (id, shape) in &bounds {
            ensure!(self.weapons.contains_item(id), "Unknown item bounds: {id}");
            shape.validate()?;
        }
        for id in self.weapons.item_ids() {
            bounds.entry(id.to_owned()).or_insert(ItemBounds::FALLBACK);
        }
        let mut spawners = crate::item_spawners::ItemSpawners::new(bounds.clone());
        // An item whose image takes paint shows its brick's colour.
        spawners.painted = self
            .weapons
            .pack
            .items
            .iter()
            .filter(|(_, item)| {
                self.weapons
                    .pack
                    .images
                    .get(&item.image)
                    .is_some_and(|image| image.paint_tint)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for (&id, brick) in &self.simulation.state().bricks {
            spawners.reconcile(
                id,
                Some(brick),
                &self.simulation.definitions,
                self.simulation.state().tick,
            )?;
        }
        self.item_spawners = spawners;
        self.weapons.set_item_bounds(bounds);
        Ok(())
    }
    pub(super) fn drop_tool(&mut self, owner: OwnerId, slot: usize, direction: Vec3) -> Result<()> {
        let peer = self.peers.get(&owner).context("Unknown connection")?;
        ensure!(peer.combat.alive, "Dead players cannot drop tools");
        let actor = ActorId(owner);
        let item = self
            .weapons
            .actor(actor)
            .and_then(|a| a.inventory.get(slot))
            .and_then(Option::as_ref)
            .context("Empty tool slot")?
            .clone();
        ensure!(
            self.item_spawners.bounds.contains_key(&item),
            "Item physics catalog is not installed"
        );
        // A reliable action may precede the first simulation tick after joining.
        // Refresh its frame now rather than throwing from stale/default coordinates.
        let mut frame = self.weapons.actor(actor).unwrap().frame.clone();
        let state = peer.player.state();
        frame.position = Vec3::from(state.feet);
        frame.eye = peer.player.eye();
        frame.direction = direction;
        frame.body_yaw = state.yaw;
        frame.velocity = Vec3::from(state.velocity);
        self.weapons.set_frame(actor, frame)?;
        let was_selected = self.weapons.actor(actor).unwrap().selected == Some(slot);
        let drop = self.weapons.drop_item(actor, slot)?;
        self.package_drop(owner, &item, slot, drop);
        self.notify(owner, Notice::Sound(ITEM_SOUND.into()));
        if was_selected {
            self.peers.get_mut(&owner).unwrap().inspection = None;
        }
        Ok(())
    }
    /// `spawnItem` event output.
    pub(super) fn spawn_event_item(&mut self, item: &str, at: Vec3, velocity: Vec3) -> Result<u64> {
        self.weapons.spawn_drop(item, at, velocity)
    }
    /// Bring the item spawners up to date with the bricks changed since the
    /// last network publish. Commands change bricks before a tick and the
    /// tick's own rules (layout swaps, streamed loads, events) change them
    /// after `step_items`, so this runs at both ends of `step`: the publish
    /// that follows a tick clears the dirty set. Reconciliation is idempotent
    /// and never resets an unchanged item's respawn clock.
    pub(super) fn reconcile_items(&mut self) -> Result<()> {
        let changed = self.dirty.read(super::dirty::Reader::Items);
        if self.item_spawners.bounds.is_empty() {
            return Ok(());
        }
        let tick = self.simulation.state().tick;
        for id in changed {
            self.item_spawners.reconcile(
                id,
                self.simulation.state().bricks.get(&id),
                &self.simulation.definitions,
                tick,
            )?;
        }
        Ok(())
    }
    pub(super) fn step_items(&mut self) -> Result<()> {
        if self.item_spawners.bounds.is_empty() {
            return Ok(());
        }
        let tick = self.simulation.state().tick;
        self.reconcile_items()?;
        let mut dynamic = crate::item_spawners::ContactIndex::default();
        for drop in self.weapons.drops() {
            if let Some(shape) = self.item_spawners.bounds.get(&drop.item) {
                let shape = ItemBounds {
                    min: (Vec3::from(shape.min) * drop.scale).to_array(),
                    max: (Vec3::from(shape.max) * drop.scale).to_array(),
                };
                dynamic.insert(drop.id, shape.transformed(drop.position, drop.rotation));
            }
        }
        // Deterministic connection order arbitrates simultaneous contact. Outside
        // minigames v20 permits pickups even from another builder's brick.
        // Balls in flight or at rest collide with players in v20
        // (`armor::onCollision` and `passBallCheck`).
        let balls: Vec<(u64, ActorId, ItemBounds)> = self
            .weapons
            .projectiles()
            .filter(|p| {
                self.weapons
                    .pack
                    .projectiles
                    .get(&p.definition)
                    .is_some_and(|d| d.sport_image.is_some())
            })
            .map(|p| {
                let r = BALL_RADIUS * p.scale;
                let bounds = ItemBounds {
                    min: (p.position - Vec3::splat(r)).to_array(),
                    max: (p.position + Vec3::splat(r)).to_array(),
                };
                (p.id, p.source, bounds)
            })
            .collect();
        let owners: Vec<OwnerId> = self.peers.keys().copied().collect();
        for owner in owners {
            let peer = &self.peers[&owner];
            if !peer.combat.alive {
                continue;
            }
            let actor = ActorId(owner);
            let contact = crate::player::item_bounds(&peer.player);
            let game = self.game_of(owner);
            let locked =
                self.teleport_lockout(owner, super::admin_players::TELEPORT_PICKUP_LOCK_MS, true);
            for (projectile, source, bounds) in &balls {
                // `sportIsInSameMinigame`: both in one game or both outside.
                if bounds.overlaps(&contact) && self.game_of(source.0) == game {
                    let _ = self.weapons.grab_ball(actor, *projectile);
                }
            }
            for id in self.item_spawners.contacts(contact) {
                // A hook earlier in this loop may have removed this spawner.
                let Some(item) = self.item_spawners.items.get(&id) else {
                    continue;
                };
                if locked || !self.item_spawners.available(id, tick) {
                    continue;
                }
                let item = item.item.clone();
                let sport = self.weapons.pack.items.get(&item).is_some_and(|d| d.sport);
                // An Add-On's own item: its rules may leave it or use it up.
                let decision = if sport {
                    Pickup::Take
                } else {
                    let decision = self.package_pickup(owner, &item, None, Some(id));
                    // The rule's edits applied as it ran: a spawner it
                    // removed (this one, used up for good) offers nothing
                    // to anyone after.
                    self.reconcile_items()?;
                    decision
                };
                let picked = match decision {
                    Pickup::Leave => continue,
                    Pickup::UseUp => Ok(()),
                    Pickup::Take if sport => self.weapons.use_sport_item(actor, &item),
                    Pickup::Take => self.weapons.give(actor, &item).map(|_| ()),
                };
                // Full inventory, duplicate item or occupied hands leave the item
                // available. Neither circumstance starts its respawn timer,
                // and neither counts as a pickup: `onItemPickup` and
                // `on_collected` fire only once the item is really gone from
                // its brick, so a builder's reward row runs once per take.
                if picked.is_ok() {
                    // A hook can remove or replace the offered item without
                    // deleting its brick. Only the item actually collected
                    // starts its own respawn timer.
                    if self.item_spawners.available(id, tick)
                        && self
                            .item_spawners
                            .items
                            .get(&id)
                            .is_some_and(|current| current.item == item)
                        && let Some(brick) = self.simulation.state().bricks.get(&id)
                    {
                        let again = brick.item_spawn.available_again(tick);
                        self.item_spawners.picked_up(id, tick, again)?;
                    }
                    if !sport && decision == Pickup::Take {
                        self.notify(owner, Notice::Sound(ITEM_SOUND.into()));
                    }
                    self.fire_input(id, "onItemPickup", Some(owner));
                    self.package_collected(owner, &item, None, Some(id));
                    // The result hooks edit the world too: a spawner they
                    // removed must not hand its item to a later contact in
                    // this same tick.
                    self.reconcile_items()?;
                }
            }
            for id in dynamic.query(contact) {
                // Another peer can have consumed this candidate earlier this tick.
                if self.weapons.is_ball_drop(id) {
                    if locked {
                        continue;
                    }
                    let source = self.weapons.drops().find(|d| d.id == id).map(|d| d.source);
                    if source.is_some_and(|s| s.0 == 0 || self.game_of(s.0) == game) {
                        let _ = self.weapons.pickup_ball(actor, id);
                    }
                } else if !locked {
                    self.take_drop(owner, id, false);
                }
            }
        }
        Ok(())
    }

    /// `owner` takes dropped item `id` into their hands if they may: the
    /// item's rules may leave it or use it up. Touching takes only the items
    /// that are not `use_only`; the Use key (a rule's `pick_up`) takes any.
    pub(super) fn take_drop(&mut self, owner: OwnerId, id: u64, by_use: bool) {
        let actor = ActorId(owner);
        if !self.weapons.pickup_ready(actor, id) {
            return;
        }
        let item = self
            .weapons
            .drops()
            .find(|d| d.id == id)
            .map(|d| d.item.clone())
            .unwrap_or_default();
        let use_only = self
            .weapons
            .pack
            .items
            .get(&item)
            .is_some_and(|i| i.use_only);
        if use_only && !by_use {
            return;
        }
        match self.package_pickup(owner, &item, Some(id), None) {
            Pickup::Leave => {}
            Pickup::UseUp => {
                self.weapons.remove_drop(id);
                self.package_collected(owner, &item, Some(id), None);
            }
            Pickup::Take => {
                if self.weapons.pickup(actor, id).is_ok() {
                    self.notify(owner, Notice::Sound(ITEM_SOUND.into()));
                    self.package_collected(owner, &item, Some(id), None);
                }
            }
        }
    }
}

#[cfg(test)]
mod destruction_tests {
    use super::*;

    #[test]
    fn destroyed_source_suspends_pickup_and_retains_elapsed_or_remaining_cooldown() {
        for due in [80, 240] {
            let mut world =
                bri_world::World::new("Item destruction".into(), "fixture".into(), vec![[1.0; 4]]);
            let mut brick = bri_world::Brick::new(
                ContentRef::Resolved(crate::testing::PLATE.into()),
                [0.25, 0.1, 0.25],
                77,
            );
            brick.item_spawn.item = Some(ContentRef::Resolved(bri_weapons::CORE_TOOLS[3].into()));
            world.bricks.insert(1, brick);
            world.next_brick_id = 2;
            let mut s = Session::new(
                crate::simulation::Simulation::new(
                    world,
                    crate::testing::definitions(),
                    vec![
                        rapier3d::prelude::ColliderBuilder::cuboid(100.0, 0.5, 100.0)
                            .translation(rapier3d::prelude::Vector::new(0.0, -0.5, 0.0)),
                    ],
                )
                .unwrap(),
            );
            s.set_item_bounds(BTreeMap::new()).unwrap();
            s.item_spawners.picked_up(1, 0, Some(due)).unwrap();
            let dropped = s
                .spawn_event_item(
                    bri_weapons::CORE_TOOLS[0],
                    Vec3::new(5.0, 0.5, 0.0),
                    Vec3::ZERO,
                )
                .unwrap();
            s.fake_kill_brick(
                1,
                super::super::debris::BrickBlast::fake_kill(Vec3::new(0.25, 0.1, 0.25), Vec3::Y),
                120,
            )
            .unwrap();
            let visitor = s
                .join(
                    "Visitor while destroyed".into(),
                    Vec3::new(0.25, 0.35, 0.25),
                    false,
                )
                .unwrap();
            for _ in 0..60 {
                s.step().unwrap();
            }
            assert!(s.simulation.state().bricks[&1].damage_hidden);
            assert!(
                s.weapon_view().static_items.is_empty(),
                "destroyed item must not be published"
            );
            assert!(
                !s.item_spawners.available(1, 1000),
                "elapsed cooldown cannot override destruction"
            );
            assert!(s.tool_inventories()[&visitor].slots[3].is_none());
            assert!(
                s.weapon_view().drops.iter().any(|d| d.id == dropped),
                "independent drop survives"
            );
            s.disconnect(visitor).unwrap();
            for _ in 0..61 {
                s.step().unwrap();
            }
            assert!(!s.simulation.state().bricks[&1].damage_hidden);
            let shown = s.weapon_view().static_items;
            assert_eq!(shown.len(), 1);
            assert_eq!(
                shown[0].available_at, due,
                "restoration must preserve the original timer"
            );
            let collector = s
                .join(
                    "Collector after restoration".into(),
                    Vec3::new(0.25, 0.35, 0.25),
                    false,
                )
                .unwrap();
            s.step().unwrap();
            assert_eq!(
                s.tool_inventories()[&collector].slots[3].is_some(),
                due <= 122
            );
            while s.simulation.state().tick <= 241 {
                s.step().unwrap();
            }
            assert!(s.tool_inventories()[&collector].slots[3].is_some());
        }
    }
}
