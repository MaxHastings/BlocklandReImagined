//! Headless audit of SpeedKart track hole bots (V21 parity): on Green Hills,
//! V21's powered holes spawned bots that moved about; the statues stayed put.
//! This loads each hole-bearing track through the mode itself and measures
//! which of its hole bots actually move once the round is live, and asserts
//! no member is left stuck dead-and-held (the late-load bug: a hole brick
//! whose bot joined inside the engine's 0.2 s respawn cooldown missed the
//! one-shot reset chain and stood bodyless until some later reset).

use bri_package::packages::{PackageSet};
use bri_package_runtime::{Catalog, Store};
use bri_sim::{
    bot_kind::{BotKind, BotPack},
    definitions::Definitions,
    player::MoveInput,
    session::{PackageSave, Session},
    simulation::Simulation,
};
use bri_world::World;
use glam::Vec3;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The game mode this test runs (the pack's own).
const MODE: &str = "gamemode_speedkart:mode/speedkart";

fn content_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("content")
}

/// The brick definitions a dedicated host builds for this content root.
fn definitions() -> Definitions {
    let root = content_root();
    let set = PackageSet::load_root(&root)
        .unwrap_or_else(|e| panic!("content packages: {e:#}"));
    let extras: Vec<(String, PathBuf)> = set
        .packages
        .iter()
        .filter(|p| p.role.is_none())
        .filter_map(|p| {
            let dir = bri_package::packages::package_dir(&root, p)
                .ok()?
                .join("assets");
            if dir.join("brick-catalog/stock-catalog.json").is_file() {
                Some((format!("{}/assets", p.dir), dir.join("brick-catalog")))
            } else {
                None
            }
        })
        .collect();
    Definitions::load_with(
        &bri_package::testing::pack_dir(&root, "brick_catalog"),
        &bri_package::testing::pack_dir(&root, "geometry"),
        &extras,
    )
    .expect("Run the documented importer first")
}

/// v20's vehicles merged with the mode's karts, as a host merges them.
fn vehicle_pack() -> bri_vehicles::Pack {
    let root = content_root();
    let base = bri_vehicles::Pack::load(
        bri_package::testing::pack_dir(&root, "vehicles").join("vehicles.json"),
    )
    .unwrap_or_else(|e| panic!("v20 vehicles: {e:#}"));
    let karts = bri_vehicles::Pack::load(
        root.join("speedkart-pack/speedkart-karts/assets/vehicles.json"),
    )
    .unwrap_or_else(|e| panic!("speedkart karts: {e:#}"));
    let (pack, problems) = base.merge(vec![("speedkart-karts".into(), karts)]);
    assert!(problems.is_empty(), "{problems:?}");
    pack
}

/// Every enabled Add-On's bot kinds, as the dedicated host collects them:
/// each package's `assets/bots.json`, a later id replacing an earlier one.
fn bot_kinds(root: &Path) -> Vec<BotKind> {
    let set = PackageSet::load_root(root)
        .unwrap_or_else(|e| panic!("content packages: {e:#}"));
    let mut by_id: BTreeMap<String, BotKind> = BTreeMap::new();
    for p in set.packages.iter().filter(|p| p.role.is_none()) {
        let Ok(dir) = bri_package::packages::package_dir(root, p) else {
            continue;
        };
        let file = dir.join("assets/bots.json");
        if !file.is_file() {
            continue;
        }
        let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
        let pack: BotPack = BotPack::from_json(&bytes)
            .unwrap_or_else(|e| panic!("{file:?}: {e:#}"));
        for kind in pack.bots {
            by_id.insert(kind.id.clone(), kind);
        }
    }
    by_id.into_values().collect()
}

/// The mode's server on its own content, with its `track` global seeded so it
/// loads the named save instead of the rotation default.
fn session_with_track(track: &str) -> Session {
    let root = content_root();
    let set = PackageSet::load_root(&root)
        .unwrap_or_else(|e| panic!("content packages: {e:#}"));
    let (catalog, problems) = Catalog::load_skipping(&root, &set, true);
    let narrowed = catalog
        .for_mode(MODE)
        .unwrap_or_else(|e| panic!("mode {MODE}: {e:#?} (skipped: {problems:?})"));
    eprintln!(
        "mode catalog packages: {:?}",
        narrowed.packages.keys().collect::<Vec<_>>()
    );

    // slugs(): descent 0, green-hills 1, harbor 2, hydro-plant 3, lighthouse
    // 4, north-pole 5, sand-castle 6.
    let index = match track {
        "descent" => 0,
        "green-hills" => 1,
        "harbor" => 2,
        "hydro-plant" => 3,
        "north-pole" => 5,
        other => panic!("no probe for {other}"),
    };
    let mut store = Store::default();
    store
        .namespace_mut("gamemode_speedkart")
        .global
        .insert("track_index".into(), json!(index));
    let save = PackageSave {
        schema_version: bri_sim::session::PACKAGE_SAVE_SCHEMA,
        store,
        world: None,
    };

    let mut s = Session::new(
        Simulation::new(
            World::new(track.into(), track.into(), vec![[1.0; 4], [0.0; 4]]),
            definitions(),
            Vec::new(),
        )
        .unwrap_or_else(|e| panic!("simulation: {e:#}")),
    );
    s.set_lan_host(false);
    s.set_world_save_root(root.clone());
    // As the host does (playable_bot_kinds): only kinds whose body this
    // game's Add-Ons provide.
    let mut kinds = bot_kinds(&root);
    kinds.retain(|kind| {
        kind.body.as_deref().is_none_or(|body| {
            narrowed.archetypes().any(|(id, _)| id == body)
        })
    });
    eprintln!("bot kinds: {:?}", kinds.iter().map(|k| k.id.as_str()).collect::<Vec<_>>());
    s.set_vehicle_pack(vehicle_pack(), kinds)
        .unwrap_or_else(|e| panic!("vehicle pack: {e:#}"));
    s.set_event_catalog(
        bri_events::Catalog::load(bri_package::testing::pack_dir(&root, "events").join("catalog.json"))
            .expect("Run the documented importer first"),
        Vec::new(),
    )
    .unwrap();
    let spawn_points = s
        .install_packages(std::sync::Arc::new(narrowed), Some(save))
        .unwrap_or_else(|e| panic!("packages: {e:#}"));
    assert!(spawn_points.is_empty(), "the mode supplies no package world");
    s
}

fn tick(s: &Session) -> u64 {
    s.simulation().state().tick
}

fn idle(s: &mut Session, owner: u64) -> u64 {
    let seq = 1_000_000 + tick(s);
    let _ = s.movement(owner, seq, MoveInput::default());
    s.step().unwrap_or_else(|e| panic!("step at {}: {e:#}", tick(&s)));
    tick(s)
}

/// Load `track` through the mode and audit its hole bots: wait for the round
/// to release, watch a window of ticks so any death is pinned to its tick,
/// assert no member is stuck dead-and-held (the late-load signature), then
/// sample every peer's feet over the movement window. V21's powered holes
/// spawn moving bots, so `min_movers` or more must move; the statues stay
/// put and are simply not counted.
fn audit(track: &str, min_movers: usize, watch_ticks: u32, sample_ticks: u32) {
    eprintln!("=== auditing {track} ===");
    let mut s = session_with_track(track);
    let p = s
        .join("Racer".into(), Vec3::new(0.0, 5.0, 0.0), false)
        .unwrap();

    // Wait until the mode has released its racers (the track is in).
    let mut released = None;
    for _ in 0..6000 {
        idle(&mut s, p);
        if s.is_alive(p) {
            released = Some(tick(&s));
            break;
        }
    }
    let l = released.unwrap_or_else(|| panic!("the racer was never released (now tick {})", tick(&s)));

    // Which save is actually loaded?
    let view = s.package_state();
    let index = view
        .packages
        .get("gamemode_speedkart")
        .and_then(|n| n.global.get("track_index"))
        .cloned()
        .unwrap_or_default();
    eprintln!("released at tick {l}; track_index: {index}");

    // Which save is really in the world? Count its bricks and bot holes.
    let state = s.simulation().state();
    let total = state.bricks.len();
    let holes = state
        .bricks
        .values()
        .filter(|b| matches!(&b.definition, bri_world::ContentRef::Resolved(k) if k.contains("hole")))
        .count();
    eprintln!("world bricks: {total}; bot holes: {holes}");

    // Watch every peer through the window so a death is pinned to its tick
    // (and place), not just noticed later.
    let mut was_alive = s.vitals().iter().map(|(o, v)| (*o, v.alive)).collect::<BTreeMap<_, _>>();
    for i in 1..=watch_ticks {
        idle(&mut s, p);
        let now = s.vitals();
        for (owner, alive) in now.iter().map(|(o, v)| (*o, v.alive)) {
            if was_alive.get(&owner).copied() == Some(true) && !alive {
                eprintln!("owner {owner} died at tick {} (t+{i})", tick(&s));
            }
        }
        was_alive = now.iter().map(|(o, v)| (*o, v.alive)).collect();
    }
    for (owner, v) in s.vitals() {
        let hit_point = v.death.and_then(|d| d.hit).and_then(|h| h.point);
        eprintln!(
            "  owner {owner}: alive={} held={} died_tick={:?} death_point={hit_point:?}",
            v.alive,
            v.respawn_held,
            v.died_tick
        );
    }

    // The late-load bug's signature: a member dead and still respawn-held long
    // after the round went live. A bot whose hole landed inside the engine's
    // 0.2 s cooldown missed the one-shot chain; no later reset has come yet,
    // so it must be standing by now.
    let stuck = s
        .vitals()
        .iter()
        .filter(|(_, v)| !v.alive && v.respawn_held)
        .map(|(o, _)| *o)
        .collect::<Vec<_>>();
    assert!(
        stuck.is_empty(),
        "{track}: members stuck dead-and-held at tick {}: {stuck:?}",
        tick(&s)
    );

    let mut first: BTreeMap<u64, Vec3> = BTreeMap::new();
    let mut last: BTreeMap<u64, Vec3> = BTreeMap::new();
    for i in 0..sample_ticks {
        idle(&mut s, p);
        if i % 120 == 60 {
            for (st, _) in s.motion_states() {
                let owner = st.owner;
                if owner == p || !s.is_alive(owner) {
                    continue;
                }
                let feet = Vec3::from(st.feet);
                first.entry(owner).or_insert(feet);
                last.insert(owner, feet);
            }
        }
    }

    eprintln!("peers other than the racer: {}", first.len());
    let mut movers = 0;
    for (owner, f) in &first {
        let moved = last[owner].distance(*f);
        if moved > 0.5 {
            movers += 1;
        }
        eprintln!("peer {owner}: moved {moved:.2} over the window");
    }

    // V21's powered holes' bots walked about while the SetBotPowered(false)
    // ones stood as statues: several must move.
    assert!(
        movers >= min_movers,
        "{track}: only {movers} of {} hole bots moved (V21's powered holes \
         spawn moving bots)",
        first.len()
    );
    eprintln!("=== {track} audit passed: {movers} movers ===");
}

#[test]
fn speedkart_track_bots_audit() {
    // One track at a time, in order: each session carries its own physics
    // world, and the tracks' brick counts keep that memory worth respecting.
    audit("green-hills", 3, 1500, 2880);
    audit("harbor", 3, 600, 1440);
    audit("hydro-plant", 3, 600, 1440);
    audit("north-pole", 1, 600, 1440);
}
