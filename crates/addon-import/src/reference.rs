//! What the base game already provides: datablocks, damage types and files
//! of a read-only v20 reference install, so an Add-On's references to them
//! become dependencies instead of unknowns.
use crate::source;
use anyhow::{Context, Result};
use bri_content::text::decode_utf8_or_windows_1252;
use bri_convert::tscript::{self, Datablock};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone)]
pub struct Owned {
    /// Add-On folder name, or `base` for the core scripts.
    pub addon: String,
    pub path: String,
    pub sha256: String,
    pub datablock: Datablock,
}

/// A declared installed dependency's converted geometry and recorded provenance.
#[derive(Debug, Clone)]
pub struct NativeBrick {
    pub mesh: bri_content::brick::Brick,
    pub source_sha256: String,
    pub native_sha256: String,
}

#[derive(Debug, Default)]
pub struct Reference {
    pub root: Option<String>,
    /// Recovered core scripts were given, so base datablocks are known.
    pub has_core: bool,
    /// The installed game's content was read (`--installed`): base
    /// datablocks are known from its brick catalog, weapons, sounds and
    /// effects.
    pub installed: bool,
    /// The installed game's own bricks, by lower-case datablock name.
    pub base_bricks: std::collections::BTreeSet<String>,
    /// Lower-case datablock name.
    pub datablocks: BTreeMap<String, Owned>,
    /// Lower-case `$DamageType::` names.
    pub damage_types: BTreeSet<String>,
    /// Lower-case function names (`gunimage::onfire`) to their Add-On.
    pub functions: BTreeMap<String, String>,
    /// Lower-case virtual paths (`add-ons/weapon_gun/bullet.dts`, `base/data/...`).
    pub files: BTreeSet<String>,
    /// Lower-case Add-On name to its spelling.
    pub addons: BTreeMap<String, String>,
    /// Globals the core scripts set to constants (`$backslot` → `4`), by
    /// lower-case name with its `$`: Add-On fields name them
    /// (`mountPoint = $BackSlot;`).
    pub globals: bri_convert::catalog::Globals,
    /// The installed game's item textures, by their lower-case source path
    /// (`base/data/shapes/black50.png`): an imported model may draw with
    /// them by that key, as its players' games already have them.
    pub item_textures: BTreeSet<String>,
    /// Every definition of a lower-case datablock name, base first, then
    /// Add-Ons in load order: several Add-Ons may declare one name.
    pub declared: BTreeMap<String, Vec<Owned>>,
    /// Lower-case Add-On name to the Add-Ons it loads first
    /// (`ForceRequiredAddOn`, `LoadRequiredAddOn`), lower-case.
    pub requires: BTreeMap<String, Vec<String>>,
    /// Brick geometry (`.blb`) of the reference's Add-Ons, by lower-case
    /// virtual path: an Add-On whose brick uses another Add-On's shape
    /// gets a copy, so it loads without that Add-On.
    pub blbs: BTreeMap<String, Vec<u8>>,
    pub native_bricks: BTreeMap<String, NativeBrick>,
    pub native_addons: BTreeSet<String>,
}

/// The Add-Ons a script loads before its own datablocks
/// (`ForceRequiredAddOn("Weapon_Package_Tier1")`), lower-case.
pub fn required_addons(text: &str) -> Vec<String> {
    static CALL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)\b(?:force|load)requiredaddon\s*\(\s*"([^"]+)"\s*\)"#)
            .expect("pattern")
    });
    CALL.captures_iter(&tscript::without_comments(text))
        .map(|c| c[1].to_ascii_lowercase())
        .collect()
}

/// A converted native package beside a legacy source is not another
/// Torque archive. Its contents must not participate in source selection.
fn native_folder(path: &Path, addon: &str) -> bool {
    if !path.is_dir() {
        return false;
    }
    let Ok(id) = crate::namespace_for(addon) else {
        return false;
    };
    let Ok(file) = bri_package::path::inside(path, "package.json") else {
        return false;
    };
    let Ok(bytes) = bri_files::read_file_bounded(&file, bri_package::library::MAX_MANIFEST_BYTES)
    else {
        return false;
    };
    bri_package_runtime::manifest::Manifest::parse(&bytes, &id).is_ok()
}

/// The Add-Ons v20 shipped with (`docs/vanilla-reference-inventory.json`).
/// Only these are the base game's; any other Add-On, whatever its prefix
/// (`Weapon_Tier1`), is a community one the player imports themselves.
pub const VANILLA: &[&str] = &[
    "Brick_Arch",
    "Brick_Checkpoint",
    "Brick_Christmas_Tree",
    "Brick_Halloween",
    "Brick_Large_Cubes",
    "Brick_Teledoor",
    "Brick_Treasure_Chest",
    "Brick_V15",
    "Decal_Default",
    "Decal_Hoodie",
    "Decal_Jirue",
    "Decal_WORM",
    "Emote_Alarm",
    "Emote_Confusion",
    "Emote_Hate",
    "Emote_Love",
    "Face_Default",
    "Face_Jirue",
    "Face_Mythbusters",
    "Item_Key",
    "Item_Skis",
    "Item_Sports",
    "Light_Animated",
    "Light_Basic",
    "Map_Bedroom",
    "Map_BedroomDark",
    "Map_Construct",
    "Map_Destruct",
    "Map_Halloween_Slate",
    "Map_Kitchen",
    "Map_KitchenDark",
    "Map_Skylands",
    "Map_Slate",
    "Map_Slate_Desert",
    "Map_Slate_Sea_Revised",
    "Map_Slate_Storm_Revised",
    "Map_Slopes",
    "Map_Tutorial",
    "Particle_Basic",
    "Particle_FX_Cans",
    "Particle_Grass",
    "Particle_Player",
    "Particle_Tools",
    "Player_Fuel_Jet",
    "Player_Jump_Jet",
    "Player_Leap_Jet",
    "Player_No_Jet",
    "Player_Quake",
    "Print_1x2f_BLPRemote",
    "Print_1x2f_Default",
    "Print_2x2f_Default",
    "Print_2x2r_Default",
    "Print_2x2r_Monitor3",
    "Print_Letters_Default",
    "Projectile_GravityRocket",
    "Projectile_Pinball",
    "Projectile_Pong",
    "Projectile_Radio_Wave",
    "Script_Player_Persistence",
    "Sound_Beeps",
    "Sound_Phone",
    "Sound_Synth4",
    "System_ReturnToBlockland",
    "Vehicle_Ball",
    "Vehicle_Flying_Wheeled_Jeep",
    "Vehicle_Horse",
    "Vehicle_Jeep",
    "Vehicle_Magic_Carpet",
    "Vehicle_Pirate_Cannon",
    "Vehicle_Rowboat",
    "Vehicle_Tank",
    "Weapon_Bow",
    "Weapon_Gun",
    "Weapon_Guns_Akimbo",
    "Weapon_Horse_Ray",
    "Weapon_Push_Broom",
    "Weapon_Rocket_Launcher",
    "Weapon_Spear",
    "Weapon_Sword",
];

/// The base-game package that ships a vanilla Add-On's content
/// (`crates/package/base-packages.json`). `base` spans several packages.
/// `None` for an Add-On v20 did not ship.
pub fn base_package(addon: &str) -> Option<&'static str> {
    if !VANILLA.iter().any(|v| v.eq_ignore_ascii_case(addon)) {
        return None;
    }
    let a = addon.to_ascii_lowercase();
    Some(match a.split('_').next().unwrap_or("") {
        "weapon" | "item" | "projectile" | "emote" => "v20-weapons",
        "vehicle" => "v20-vehicles",
        "brick" | "print" => "v20-bricks",
        "map" => "v20-map-bundle",
        "sound" | "music" => "v20-audio",
        "particle" => "v20-effects",
        _ => return None,
    })
}

impl Reference {
    pub fn add_script(&mut self, addon: &str, text: &str, path: &str) {
        let Ok(script) = tscript::read(text, path) else {
            return;
        };
        for d in &script.datablocks {
            let mut datablock = d.clone();
            crate::resolve_file_fields(&mut datablock, path);
            let owned = Owned {
                addon: addon.into(),
                path: path.into(),
                sha256: script.sha256.clone(),
                datablock,
            };
            let key = d.name.to_ascii_lowercase();
            self.datablocks
                .entry(key.clone())
                .or_insert_with(|| owned.clone());
            self.declared.entry(key).or_default().push(owned);
        }
        for f in &script.functions {
            self.functions
                .insert(f.qualified().to_ascii_lowercase(), addon.into());
        }
        if let Ok(types) = bri_weapons_import::damage_types(text) {
            self.damage_types
                .extend(types.into_iter().map(|t| t.name.to_ascii_lowercase()));
        }
    }

    /// Each datablock name several Add-Ons declare, as it stood when
    /// `addon` loaded: Add-Ons load in name order, each after the ones it
    /// requires, and only those before `addon` or required by it
    /// (`required`) have run. Declaring a name again sets its fields on
    /// the one datablock, so later fields win and the rest stay. A name
    /// none of those declare keeps its first declaration.
    pub fn settle_for(&mut self, addon: &str, required: &[String]) {
        let me = addon.to_ascii_lowercase();
        let mut order: Vec<String> = vec!["base".into()];
        // Explicit postorder traversal preserves dependency-first ordering
        // without arbitrarily cutting long chains or revisiting cycles.
        let mut seen = BTreeSet::from(["base".to_owned()]);
        let mut visit = |start: &str| {
            let mut stack = vec![(start.to_owned(), false)];
            while let Some((name, returning)) = stack.pop() {
                if returning {
                    order.push(name);
                } else if seen.insert(name.clone()) {
                    if let Some(deps) = self.requires.get(&name) {
                        stack.push((name, true));
                        stack.extend(deps.iter().rev().map(|d| (d.clone(), false)));
                    } else {
                        order.push(name);
                    }
                }
            }
        };
        for a in self.addons.keys().filter(|a| **a < me) {
            visit(a);
        }
        for d in required {
            visit(&d.to_ascii_lowercase());
        }
        let positions: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i))
            .collect();
        for (name, all) in &self.declared {
            if all.len() < 2 {
                continue;
            }
            let mut loaded: Vec<(usize, &Owned)> = all
                .iter()
                .filter_map(|o| {
                    let name = o.addon.to_ascii_lowercase();
                    let at = *positions.get(name.as_str())?;
                    Some((at, o))
                })
                .collect();
            loaded.sort_by_key(|(at, _)| *at);
            let Some(((_, first), rest)) = loaded.split_first() else {
                continue;
            };
            let mut settled = (*first).clone();
            for (_, o) in rest {
                if !o
                    .datablock
                    .class
                    .eq_ignore_ascii_case(&settled.datablock.class)
                {
                    continue;
                }
                settled.datablock.fields.extend(
                    o.datablock
                        .fields
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
                if o.datablock.parent.is_some() {
                    settled.datablock.parent = o.datablock.parent.clone();
                }
                settled.addon = o.addon.clone();
                settled.path = o.path.clone();
                settled.sha256 = o.sha256.clone();
            }
            self.datablocks.insert(name.clone(), settled);
        }
    }

    /// Base datablocks are known, from recovered core scripts or the
    /// installed game.
    pub fn knows_base(&self) -> bool {
        self.has_core || self.installed
    }

    /// Recovered core scripts only, with no reference install.
    pub fn core_only(core: &[std::path::PathBuf]) -> Result<Self> {
        let mut r = Self::default();
        r.add_core(core)?;
        Ok(r)
    }

    fn add_core(&mut self, core: &[std::path::PathBuf]) -> Result<()> {
        self.has_core |= !core.is_empty();
        for core in core {
            let text = String::from_utf8(bri_files::read_file_bounded(
                core,
                source::MAX_MEMBER_BYTES,
            )?)
            .with_context(|| format!("reading core script {}", core.display()))?;
            let name = core
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            let path = format!("base/server/scripts/{name} (recovered)");
            self.add_script("base", &text, &path);
            if let Ok(script) = tscript::read(&text, &path) {
                for g in &script.globals {
                    if let Some(v) = bri_convert::catalog::constant_global(
                        &g.value,
                        "base/server/scripts",
                        &self.globals,
                    ) {
                        self.globals.insert(g.name.to_ascii_lowercase(), v);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn load(root: &Path, core: &[std::path::PathBuf]) -> Result<Self> {
        let mut r = Self {
            root: Some(root.display().to_string()),
            ..Self::default()
        };
        r.add_core(core)?;
        let base = root.join("base");
        let mut stack = match std::fs::symlink_metadata(&base) {
            Ok(meta) => {
                anyhow::ensure!(
                    meta.is_dir() && !bri_files::is_link(&meta),
                    "reference base must be an ordinary directory: {}",
                    base.display()
                );
                vec![base]
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e.into()),
        };
        while let Some(dir) = stack.pop() {
            for entry in
                std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))?
            {
                let p = entry?.path();
                let meta = std::fs::symlink_metadata(&p)?;
                anyhow::ensure!(
                    !bri_files::is_link(&meta),
                    "linked reference member: {}",
                    p.display()
                );
                if meta.is_dir() {
                    stack.push(p);
                } else if meta.is_file() {
                    let rel = p.strip_prefix(root)?;
                    r.files.insert(
                        rel.to_string_lossy()
                            .replace('\\', "/")
                            .to_ascii_lowercase(),
                    );
                }
            }
        }
        let addons_root = root.join("Add-Ons");
        let meta = std::fs::symlink_metadata(&addons_root)
            .context("reference install has no Add-Ons folder")?;
        anyhow::ensure!(
            meta.is_dir() && !bri_files::is_link(&meta),
            "linked reference Add-Ons directory"
        );
        let mut addons: Vec<_> = std::fs::read_dir(&addons_root)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<std::io::Result<_>>()?;
        addons.sort();
        for path in addons {
            r.add_addon(&path);
        }
        Ok(r)
    }

    /// Reads the Add-On at `path` (a folder or zip) into the reference, as
    /// one of its install's Add-Ons. False when it is neither or unreadable.
    pub fn add_addon(&mut self, path: &Path) -> bool {
        let is_zip = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip && !path.is_dir() {
            return false;
        }
        let Ok(src) = source::read(path) else {
            return false;
        };
        self.add_source(src);
        true
    }

    fn add_source(&mut self, src: source::Source) {
        self.addons
            .insert(src.name.to_ascii_lowercase(), src.name.clone());
        for (key, file) in &src.files {
            self.files.insert(key.clone());
            if key.ends_with(".blb") {
                self.blbs.insert(key.clone(), file.bytes.clone());
            }
            if key.ends_with(".cs") {
                let text = decode_utf8_or_windows_1252(&file.bytes);
                self.requires
                    .entry(src.name.to_ascii_lowercase())
                    .or_default()
                    .extend(required_addons(&text));
                self.add_script(&src.name, &text, &file.path);
            }
        }
    }

    /// Adds the Add-Ons `required` names, and the ones they require in
    /// turn, from `folder` (the one the imported copy is in, as v20's
    /// Add-Ons folder held them side by side) where the reference lacks
    /// them.
    pub fn add_beside(&mut self, folder: &Path, required: &[String]) -> Result<()> {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut near: Vec<std::path::PathBuf> = entries
            .map(|e| e.map(|e| e.path()))
            .collect::<std::io::Result<_>>()?;
        near.sort();
        let mut wanted: Vec<String> = required.iter().map(|a| a.to_ascii_lowercase()).collect();
        let mut tried = std::collections::BTreeSet::new();
        while let Some(a) = wanted.pop() {
            if self.addons.contains_key(&a) || !tried.insert(a.clone()) {
                continue;
            }
            let found: Vec<_> = near
                .iter()
                .filter(|p| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_ascii_lowercase());
                    (name.as_deref() == Some(a.as_str()) || name == Some(format!("{a}.zip")))
                        && !native_folder(p, &a)
                })
                .collect();
            if let Some(path) = found.first() {
                let first = source::read(path)
                    .with_context(|| format!("reading required Add-On {}", found[0].display()))?;
                for path in &found[1..] {
                    let other = source::read(path)
                        .with_context(|| format!("reading required Add-On {}", path.display()))?;
                    let identical = first.refused.is_empty()
                        && other.refused.is_empty()
                        && first.files.len() == other.files.len()
                        && first.files.iter().all(|(key, file)| {
                            other.files.get(key).is_some_and(|f| f.bytes == file.bytes)
                        });
                    anyhow::ensure!(
                        identical,
                        "conflicting sources for required Add-On {a}: {} and {}",
                        found[0].display(),
                        path.display()
                    );
                }
                self.add_source(first);
                wanted.extend(
                    self.requires
                        .get(&a)
                        .into_iter()
                        .flatten()
                        .map(|r| r.to_ascii_lowercase()),
                );
            }
        }
        Ok(())
    }

    /// Read only geometry explicitly attributed to a required installed
    /// Add-On. Never search unrelated packages or match by basename.
    pub fn add_installed_dependencies(
        &mut self,
        content: &Path,
        required: &[String],
    ) -> Result<()> {
        let set = bri_package::packages::PackageSet::load_root(content)?;
        for addon in required {
            let lower = addon.to_ascii_lowercase();
            if self.addons.contains_key(&lower) {
                continue;
            }
            let package = crate::namespace_for(addon)?;
            let rel = set
                .packages
                .iter()
                .find(|p| p.id == package)
                .map(|p| p.dir.clone())
                .unwrap_or_else(|| format!("addons/{package}"));
            let Ok(dir) = bri_package::path::inside(content, &rel) else {
                continue;
            };
            let read = |name: &str| -> Option<Vec<u8>> {
                let file = bri_package::path::inside(&dir, name).ok()?;
                bri_files::read_file_bounded(&file, source::MAX_MEMBER_BYTES).ok()
            };
            let Some(manifest) = read("package.json") else {
                continue;
            };
            let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&manifest) else {
                continue;
            };
            if manifest["id"].as_str() != Some(package.as_str()) {
                continue;
            }
            self.addons.insert(lower.clone(), addon.clone());
            self.native_addons.insert(lower.clone());
            let Some(report) = read("import-report.json") else {
                continue;
            };
            let Ok(report) = serde_json::from_slice::<serde_json::Value>(&report) else {
                continue;
            };
            if !report["source"]["name"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(addon))
            {
                continue;
            }
            let Some(catalog) = read("assets/content.json") else {
                continue;
            };
            let Ok(catalog) = serde_json::from_slice::<serde_json::Value>(&catalog) else {
                continue;
            };
            for asset in report["assets"].as_array().into_iter().flatten() {
                if asset["kind"].as_str() != Some("brick_geometry")
                    || asset["status"].as_str() != Some("converted")
                {
                    continue;
                }
                let (Some(path), Some(native_id), Some(output), Some(source_sha256)) = (
                    asset["source"].as_str(),
                    asset["id"].as_str(),
                    asset["output"].as_str(),
                    asset["sha256"].as_str(),
                ) else {
                    continue;
                };
                let key = path.replace('\\', "/").to_ascii_lowercase();
                if !key.starts_with(&format!("add-ons/{lower}/"))
                    || !key.ends_with(".blb")
                    || bri_package::path::problem(&key).is_some()
                    || !native_id.starts_with(&format!("{package}:brick_geometry/"))
                    || !output.starts_with("assets/bricks/")
                    || source_sha256.len() != 64
                    || !source_sha256.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    continue;
                }
                let listed = catalog["content"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["kind"].as_str() == Some("brick_geometry")
                            && item["id"].as_str() == Some(native_id)
                            && item["file"].as_str() == Some(output)
                    })
                });
                if !listed {
                    continue;
                }
                let Ok(file) = bri_package::path::inside(&dir, output) else {
                    continue;
                };
                let Ok(bytes) = bri_files::read_file_bounded(&file, source::MAX_MEMBER_BYTES)
                else {
                    continue;
                };
                let Ok(mesh) = serde_json::from_slice::<bri_content::brick::Brick>(&bytes) else {
                    continue;
                };
                if mesh.id != native_id || mesh.validate().is_err() {
                    continue;
                }
                let value = NativeBrick {
                    mesh,
                    source_sha256: source_sha256.to_ascii_lowercase(),
                    native_sha256: source::hash(&bytes),
                };
                anyhow::ensure!(
                    !self.native_bricks.contains_key(&key),
                    "ambiguous installed geometry {key}"
                );
                self.files.insert(key.clone());
                self.native_bricks.insert(key, value);
            }
        }
        Ok(())
    }

    /// The base game's sound that plays `file` (`base/data/sound/clickMove.wav`
    /// is `clickMoveSound`): an Add-On's own profile of a base file plays
    /// the same sound, which the game already has by that name.
    pub fn base_sound(&self, file: &str) -> Option<&str> {
        self.datablocks
            .values()
            .filter(|o| o.addon == "base")
            .map(|o| &o.datablock)
            .filter(|d| d.class.eq_ignore_ascii_case("AudioProfile"))
            .find(|d| {
                d.fields
                    .get("filename")
                    .is_some_and(|f| crate::literal(f).eq_ignore_ascii_case(file))
            })
            .map(|d| d.name.as_str())
    }

    /// Finds a file with Torque's implicit extensions (`iconName`, textures).
    pub fn has_file(&self, path: &str) -> Option<String> {
        let p = path.to_ascii_lowercase();
        ["", ".png", ".jpg", ".dts", ".wav", ".ogg", ".blb"]
            .iter()
            .map(|e| format!("{p}{e}"))
            .find(|c| self.files.contains(c))
    }

    /// The Add-On a root-relative path belongs to (`add-ons/weapon_gun/x` → `Weapon_Gun`).
    pub fn addon_of(&self, path: &str) -> Option<String> {
        let p = path.to_ascii_lowercase();
        if p.starts_with("base/") {
            return Some("base".into());
        }
        let rest = p.strip_prefix("add-ons/")?;
        let name = rest.split('/').next()?;
        Some(
            self.addons
                .get(name)
                .cloned()
                .unwrap_or_else(|| name.to_owned()),
        )
    }
}

/// A field value as script source: a quoted string.
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The Add-On a v20 source path belongs to: `Add-Ons/Weapon_Gun/server.cs`
/// is `Weapon_Gun`, anything under `base/` is `base`.
fn addon_of_source(path: &str) -> String {
    let p = path.replace('\\', "/");
    let lower = p.to_ascii_lowercase();
    match lower.strip_prefix("add-ons/") {
        Some(_) => p["add-ons/".len()..]
            .split('/')
            .next()
            .unwrap_or("base")
            .to_owned(),
        None => "base".into(),
    }
}

impl Reference {
    /// Adds what the installed game provides, from its content root: the
    /// stock brick catalog's bricks (with their fields, so an Add-On brick
    /// can inherit from `brick1x1Data`), the weapons pack's datablocks, the
    /// sound profiles and the effects' particles and emitters. Packs the
    /// game does not have are skipped. Only names and declared fields are
    /// read; nothing of the base game is copied into an import.
    /// The installed game's texture for a model material an Add-On does
    /// not carry: v20's stock materials (`blank`, `black50`, `gray75` and
    /// the rest in `base/data/shapes`) are what Add-On models lean on when
    /// they ship no copy, as Loz's Hookshot does. The key is the one
    /// players' games already load it by, so nothing is copied.
    /// The installed game's sound file at the v20 path `path`
    /// (`base/data/sound/vehicleExplosion.wav`, or a default Add-On's), in
    /// the spelling the game's sound bank finds it by: an Add-On's
    /// `AudioProfile` may play it without shipping a copy.
    pub fn stock_sound(&self, path: &str) -> Option<String> {
        let key = path.trim().replace('\\', "/").to_ascii_lowercase();
        ((key.ends_with(".wav") || key.ends_with(".ogg")) && self.files.contains(&key))
            .then_some(key)
    }
    pub fn base_texture(&self, material: &str) -> Option<String> {
        ["", ".png", ".jpg", ".jpeg"]
            .iter()
            .map(|ext| format!("base/data/shapes/{material}{ext}").to_ascii_lowercase())
            .find(|key| self.item_textures.contains(key))
    }

    pub fn add_installed(&mut self, content: &Path) -> Result<()> {
        let set = bri_package::packages::PackageSet::load_root(content)
            .with_context(|| format!("reading the installed game at {}", content.display()))?;
        self.installed = true;
        let dir = |role: &str| set.role_dir(content, role).ok();
        if let Some(dir) = dir("brick_catalog") {
            self.add_installed_bricks(&dir.join("stock-catalog.json"))?;
        }
        if let Some(dir) = dir("weapons") {
            let path = dir.join("weapons.json");
            let pack: bri_weapons::Pack = serde_json::from_slice(
                &bri_files::read_file_bounded(&path, source::MAX_MEMBER_BYTES)
                    .with_context(|| format!("reading {}", path.display()))?,
            )
            .with_context(|| path.display().to_string())?;
            for d in pack.definitions {
                let addon = addon_of_source(&d.source.path);
                self.installed_datablock(
                    &addon,
                    &d.source.path,
                    d.class,
                    &d.name,
                    d.parent,
                    d.fields,
                );
            }
            for r in pack.resources {
                self.files.insert(r.path.to_ascii_lowercase());
            }
        }
        if let Some(dir) = dir("item_presentation") {
            let path = dir.join("presentation.json");
            let manifest: serde_json::Value = serde_json::from_slice(
                &bri_files::read_file_bounded(&path, source::MAX_MEMBER_BYTES)
                    .with_context(|| format!("reading {}", path.display()))?,
            )
            .with_context(|| path.display().to_string())?;
            if let Some(textures) = manifest["textures"].as_object() {
                self.item_textures
                    .extend(textures.keys().map(|k| k.to_ascii_lowercase()));
            }
        }
        if let Some(dir) = dir("audio") {
            let path = dir.join("manifest.json");
            let manifest: serde_json::Value = serde_json::from_slice(
                &bri_files::read_file_bounded(&path, source::MAX_MEMBER_BYTES)
                    .with_context(|| format!("reading {}", path.display()))?,
            )?;
            // Its clips by the v20 paths they were read from, for Add-On
            // profiles that name one.
            for c in manifest["clips"].as_array().into_iter().flatten() {
                for source in c["sources"].as_array().into_iter().flatten() {
                    if let Some(path) = source["virtual_path"].as_str() {
                        self.files
                            .insert(path.replace('\\', "/").to_ascii_lowercase());
                    }
                }
            }
            for s in manifest["sounds"].as_array().into_iter().flatten() {
                let (Some(name), Some(addon)) = (s["name"].as_str(), s["package"].as_str()) else {
                    continue;
                };
                // Its clip's id carries the file it plays
                // (`v20/clip/base/data/sound/clickMove.wav`).
                let fields = s["clip"]
                    .as_str()
                    .and_then(|c| c.strip_prefix("v20/clip/"))
                    .map(|file| BTreeMap::from([("filename".to_owned(), quoted(file))]))
                    .unwrap_or_default();
                self.installed_datablock(addon, "", "AudioProfile".into(), name, None, fields);
            }
        }
        if let Some(dir) = dir("effects") {
            let path = dir.join("effects.json");
            let library: serde_json::Value = serde_json::from_slice(
                &bri_files::read_file_bounded(&path, source::MAX_MEMBER_BYTES)
                    .with_context(|| format!("reading {}", path.display()))?,
            )?;
            // The base game's particle textures, by the key particles name
            // them (`base/data/particles/dot`).
            if let Some(textures) = library["textures"].as_object() {
                self.files
                    .extend(textures.keys().map(|k| k.to_ascii_lowercase()));
            }
            for (key, class) in [
                ("particles", "ParticleData"),
                ("emitters", "ParticleEmitterData"),
            ] {
                let entries: Vec<&serde_json::Value> = match &library[key] {
                    serde_json::Value::Array(a) => a.iter().collect(),
                    serde_json::Value::Object(m) => m.values().collect(),
                    _ => vec![],
                };
                for e in entries {
                    let Some(name) = e["name"]
                        .as_str()
                        .or_else(|| e["id"].as_str().and_then(|i| i.rsplit('/').next()))
                    else {
                        continue;
                    };
                    self.installed_datablock("base", "", class.into(), name, None, BTreeMap::new());
                }
            }
        }
        Ok(())
    }

    fn add_installed_bricks(&mut self, path: &Path) -> Result<()> {
        let catalog: bri_content::brick::Catalog = serde_json::from_slice(
            &bri_files::read_file_bounded(path, source::MAX_MEMBER_BYTES)
                .with_context(|| format!("reading {}", path.display()))?,
        )
        .with_context(|| path.display().to_string())?;
        for b in catalog.bricks {
            let (Some(name), Some(mesh)) = (
                b.id.strip_prefix("v20/brick/"),
                b.mesh_id.strip_prefix("v20/"),
            ) else {
                continue;
            };
            self.files.insert(mesh.to_ascii_lowercase());
            self.base_bricks.insert(name.to_ascii_lowercase());
            let addon = addon_of_source(mesh);
            let mut fields = BTreeMap::new();
            fields.insert("brickfile".into(), quoted(mesh));
            fields.insert("uiname".into(), quoted(&b.display_name));
            fields.insert("category".into(), quoted(&b.category));
            fields.insert("subcategory".into(), quoted(&b.subcategory));
            if !b.icon_source.is_empty() {
                self.files
                    .insert(format!("{}.png", b.icon_source.to_ascii_lowercase()));
                fields.insert("iconname".into(), quoted(&b.icon_source));
            }
            if let Some(c) = &b.collision_source {
                fields.insert("collisionshapename".into(), quoted(c));
            }
            if let Some(a) = &b.print_aspect_ratio {
                fields.insert("printaspectratio".into(), quoted(a));
            }
            if let Some(k) = &b.special_kind {
                fields.insert("specialbricktype".into(), quoted(k));
            }
            fields.insert("orientationfix".into(), b.orientation_fix.to_string());
            fields.insert("cancover".into(), u8::from(b.can_cover).to_string());
            fields.insert(
                "indestructable".into(),
                u8::from(b.indestructible).to_string(),
            );
            fields.extend(b.other_properties);
            self.installed_datablock(&addon, mesh, "fxDTSBrickData".into(), name, None, fields);
        }
        Ok(())
    }

    fn installed_datablock(
        &mut self,
        addon: &str,
        path: &str,
        class: String,
        name: &str,
        parent: Option<String>,
        fields: BTreeMap<String, String>,
    ) {
        if name.is_empty() {
            return;
        }
        if addon != "base" {
            self.addons
                .entry(addon.to_ascii_lowercase())
                .or_insert_with(|| addon.to_owned());
        }
        // A reference install or core script already declaring it wins: it
        // is the source the installed content was converted from.
        self.datablocks
            .entry(name.to_ascii_lowercase())
            .or_insert_with(|| Owned {
                addon: addon.into(),
                path: format!("{path} (installed)"),
                sha256: String::new(),
                datablock: Datablock {
                    class,
                    name: name.into(),
                    parent,
                    fields,
                    line: 0,
                },
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_order_does_not_drop_deep_or_cyclic_references() {
        let mut r = Reference::default();
        // A required dependency deeper than the former cutoff still
        // contributes its fields before the direct dependency overrides them.
        for i in 0..40 {
            r.requires
                .insert(format!("dep{i}"), vec![format!("dep{}", i + 1)]);
        }
        r.requires.insert("dep40".into(), vec!["dep0".into()]);
        r.add_script(
            "dep40",
            "datablock fxDTSBrickData (sampleData) { category = \"deep\"; };",
            "deep.cs",
        );
        r.add_script(
            "dep0",
            "datablock fxDTSBrickData (sampleData) { uiName = \"root\"; };",
            "root.cs",
        );
        r.settle_for("import", &["dep0".into()]);
        let result = &r.datablocks["sampledata"];
        assert_eq!(result.addon, "dep0");
        assert!(result.datablock.fields.contains_key("category"));
        assert!(result.datablock.fields.contains_key("uiname"));
    }

    #[test]
    fn unreadable_required_source_is_not_mistaken_for_missing() {
        let root = tempfile::tempdir().unwrap();
        let mut r = Reference::default();
        r.add_beside(root.path(), &["missing".into()]).unwrap();
        std::fs::write(root.path().join("broken.zip"), b"not an archive").unwrap();
        assert!(r.add_beside(root.path(), &["broken".into()]).is_err());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn reference_base_walk_does_not_escape_through_links() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("base");
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(&base).unwrap();
        std::fs::create_dir(root.path().join("Add-Ons")).unwrap();
        std::fs::write(outside.path().join("unrelated.txt"), "untouched").unwrap();
        let link = base.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd.exe")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(&link)
                .arg(outside.path())
                .status()
                .unwrap()
                .success()
        );
        assert!(Reference::load(root.path(), &[]).is_err());
        #[cfg(windows)]
        std::fs::remove_dir(&link).unwrap();
        #[cfg(unix)]
        std::fs::remove_file(&link).unwrap();
        assert_eq!(
            std::fs::read_to_string(outside.path().join("unrelated.txt")).unwrap(),
            "untouched"
        );
        assert!(Reference::load(root.path(), &[]).is_ok());
    }
}
