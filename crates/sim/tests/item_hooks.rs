//! Add-On rules and their own items and shots, played through the
//! authoritative session with a made-up package: `on_pickup` (an ammo box
//! used up where it lies, a mine left alone), `on_drop` data a dropped gun
//! keeps for whoever picks it up, `on_projectile_hit`, `take_item`,
//! `drop_item`, tool-only commands, the cancel key and the player's
//! muzzle and tools.
use bri_package::packages::{PackageEntry, PackageSet, Side};
use bri_package_runtime::Catalog;
use bri_sim::{
    definitions::Definitions,
    session::{Command, PackageArg, PackageCommand, Session},
    simulation::Simulation,
};
use bri_world::{OwnerId, World};
use glam::Vec3;
use rapier3d::prelude::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::Arc,
    sync::atomic::{AtomicUsize, Ordering},
};

const SCRIPT: &str = r#"
fn on_pickup(p, item, info) {
    set("touches", get("touches") + 1);
    if item == "kit:weapon/ammo" {
        // A bag left by `drop_item` carries its own count.
        set("rounds", get("rounds") + if info.data != () { info.data.rounds } else { 10 });
        return "take";
    }
    if item == "kit:weapon/mine" { return false; }
    if info.data != () { set("mag", info.data.rounds); }
    ()
}
fn on_drop(p, item, slot) { #{ rounds: 7 } }
fn on_projectile_hit(hit) {
    set("hit", `${hit.kind}|${hit.by}|${hit.projectile}|${hit.ny}`);
}
fn on_explosion(b) {
    set("boom", `${b.projectile}|${b.by}|${b.radius}|${b.y > 0.0}`);
    set("blast_normal", [b.nx, b.ny, b.nz]);
}
fn cmd_lob(p) { fire("kit:projectile/blast", 30.0, 5.0, 30.0, 0.0, -10.0, 0.0, p); }
fn cmd_contact_blast(p) { fire("kit:projectile/contact", 30.0, 5.0, 30.0, 0.0, -10.0, 0.0, p); }
fn cmd_shoot(p) { fire("kit:projectile/round", 30.0, 5.0, 30.0, 0.0, -60.0, 0.0, p); }
fn cmd_toss(p, item, x, z) { drop_item(item, x, 0.2, z); }
fn cmd_bag(p, x, z) { drop_item("kit:weapon/ammo", x, 0.2, z, 0.0, 0.0, 0.0, #{ rounds: 25 }); }
fn cmd_renew(p, id, seconds) { require(renew_drop(id, seconds)); }
fn cmd_place_missing_mover(p) {
    place_item("kit:weapon/gun", 4.0, 0.2, 4.0, 0.0, 1.0, 0.0, "missing", 30);
}
fn cmd_require_missing_mover(p) {
    require(place_item("kit:weapon/gun", 4.0, 0.2, 4.0, 0.0, 1.0, 0.0, "missing", 30));
}
fn cmd_grab(p, id) { pick_up(p, id); }
fn cmd_take(p, item) { take_item(p, item); }
fn cmd_give(p, item) { give_item(p, item, true); }
fn cmd_facts(p) {
    let me = player(p);
    set("tools", me.tools.len());
    set("gun_slot", me.tools.index_of("kit:weapon/gun"));
    set("muzzle", me.my - me.ey);
}
fn cmd_fire(p) { set("fired", get("fired") + 1); }
fn cmd_mode(p) { set("mode", get("mode") + 1); }
fn on_collected(p, item, info) {
    set("collected", get("collected") + 1);
    set("collected_from", if info.drop != () { "drop" } else { "spawner" });
}
// A shop: the charge is kept only if the item really reaches the player.
fn cmd_buy(p, item) {
    add_player(p, "bits", -5);
    require(give_item(p, item, false));
    set("sales", get("sales") + 1);
}
fn cmd_buy_equipped(p, item) {
    add_player(p, "bits", -5);
    require(give_item(p, item, true));
    set("sales", get("sales") + 1);
}
fn cmd_buy_pair(p) {
    add_player(p, "bits", -5);
    require(give_item(p, "kit:weapon/gun", false));
    require(give_item(p, "kit:weapon/mine", false));
    set("sales", get("sales") + 1);
}
fn cmd_trade(p) {
    require(take_item(p, "kit:weapon/gun"));
    require(give_item(p, "kit:weapon/ammo", false));
}
fn cmd_selected_trade(p, item) {
    add_player(p, "bits", -5);
    require(take_item(p, "kit:weapon/gun"));
    require(give_item(p, item, false));
    set("sales", get("sales") + 1);
}
fn cmd_double_take(p, first, second) {
    add_player(p, "bits", -5);
    require(take_item(p, first));
    require(take_item(p, second));
    set("sales", get("sales") + 1);
}
fn cmd_mount_gun_left(p) {
    mount_image(p, "kit:image/gun", 1);
}
fn cmd_keep_gun_left(p) {
    mount_image(p, "kit:image/gun", 1, #{ keep: true });
}
fn cmd_fill_events(p, f, count) {
    for i in 0..count {
        if i % 2 == 0 {
            mount_image(f, "kit:image/gun", 2);
        } else {
            mount_image(f, (), 2);
        }
    }
}
fn cmd_fill_rounds(p, f, count) {
    for i in 0..count {
        set_rounds(f, "kit:weapon/mag", 12);
    }
}
// Buying back: paid only if there was an item to take.
fn cmd_sell(p, item) {
    add_player(p, "bits", 5);
    require(take_item(p, item));
}
fn cmd_fill(p) {
    for item in ["kit:weapon/f1", "kit:weapon/f2", "kit:weapon/f3", "kit:weapon/f4",
                 "kit:weapon/f5", "kit:weapon/f6", "kit:weapon/f7", "kit:weapon/f8"] {
        give_item(p, item, false);
    }
}
fn cmd_bits(p) { set("bits", get_player(p, "bits")); }
fn cmd_bad_require(p) { require(99); }
"#;

fn behaviour() -> Value {
    let command = |name: &str, args: &[&str]| json!({ "name": name, "args": args });
    let counter = json!({ "default": 0, "visible": "everyone" });
    json!({
        "schema_version": 1,
        "script": "main.rhai",
        "on_pickup": true,
        "on_drop": true,
        "on_collected": true,
        "on_projectile_hit": true,
        "on_explosion": true,
        "commands": [
            command("shoot", &[]),
            command("lob", &[]),
            command("contact_blast", &[]),
            command("toss", &["string", "float", "float"]),
            command("bag", &["float", "float"]),
            command("renew", &["int", "int"]),
            command("place_missing_mover", &[]),
            command("require_missing_mover", &[]),
            command("grab", &["int"]),
            command("take", &["string"]),
            command("give", &["string"]),
            command("facts", &[]),
            command("buy", &["string"]),
            command("buy_equipped", &["string"]),
            command("buy_pair", &[]),
            command("trade", &[]),
            command("selected_trade", &["string"]),
            command("double_take", &["string", "string"]),
            command("mount_gun_left", &[]),
            command("keep_gun_left", &[]),
            command("fill_events", &["int", "int"]),
            command("fill_rounds", &["int", "int"]),
            command("sell", &["string"]),
            command("fill", &[]),
            command("bits", &[]),
            command("bad_require", &[]),
            { "name": "fire", "tool_only": true },
            { "name": "mode", "tool_only": true }
        ],
        "state": {
            "player": { "bits": { "default": 10, "visible": "everyone" } },
            "global": {
                "touches": counter, "rounds": counter, "mag": counter,
                "tools": counter, "gun_slot": counter, "muzzle": { "default": 0.0, "visible": "everyone" },
                "fired": counter, "mode": counter, "collected": counter, "sales": counter,
                "bits": counter,
                "collected_from": { "default": "", "visible": "everyone" },
                "hit": { "default": "", "visible": "everyone" },
                "boom": { "default": "", "visible": "everyone" },
                "blast_normal": { "default": [], "visible": "everyone" }
            }
        }
    })
}

/// A gun whose trigger runs `kit:fire` and whose cancel key runs
/// `kit:mode`, an ammo box and a mine nobody holds, and a round.
fn weapons() -> bri_weapons::Pack {
    let pack = json!({
        "schema_version": 5,
        "id": "kit",
        "items": {
            "kit:weapon/gun": { "ui_name": "Kit Gun", "image": "kit:image/gun" },
            "kit:weapon/mag": { "ui_name": "Kit Magazine", "image": "kit:image/mag" },
            "kit:weapon/ammo": { "ui_name": "Kit Ammo" },
            "kit:weapon/mine": { "ui_name": "Kit Mine" },
            "kit:weapon/crate": { "ui_name": "Kit Crate", "use_only": true },
            "kit:weapon/f1": { "ui_name": "Filler 1" },
            "kit:weapon/f2": { "ui_name": "Filler 2" },
            "kit:weapon/f3": { "ui_name": "Filler 3" },
            "kit:weapon/f4": { "ui_name": "Filler 4" },
            "kit:weapon/f5": { "ui_name": "Filler 5" },
            "kit:weapon/f6": { "ui_name": "Filler 6" },
            "kit:weapon/f7": { "ui_name": "Filler 7" },
            "kit:weapon/f8": { "ui_name": "Filler 8" }
        },
        "images": {
            "kit:image/gun": {
                "commands": { "states": { "onfire": "kit:fire" }, "cancel": "kit:mode" },
                "states": [
                    { "name": "Activate", "ticks": 6, "timeout": 1 },
                    { "name": "Ready", "down": 2 },
                    { "name": "Fire", "ticks": 12, "script": "onFire", "timeout": 3 },
                    { "name": "Hold", "up": 1 }
                ]
            },
            "kit:image/mag": {
                "magazine": { "size": 31, "ammo": "kit", "reload_ticks": 1, "reserve": 0, "max_reserve": 100 },
                "states": [
                    { "name": "Activate", "ticks": 1, "timeout": 1 },
                    { "name": "Ready" }
                ]
            }
        },
        "projectiles": {
            "kit:projectile/contact": {
                "speed": 10.0, "lifetime_ticks": 600, "fade_ticks": 0,
                "collide_players": false,
                "explosion": { "damage": 0.0, "radius": 20.0 }
            },
            "kit:projectile/round": { "speed": 60.0, "lifetime_ticks": 240, "fade_ticks": 240 },
            "kit:projectile/blast": {
                "speed": 10.0, "lifetime_ticks": 600, "fade_ticks": 0, "ballistic": true,
                "gravity": 3.0, "elasticity": 0.5, "friction": 0.0, "arm_ticks": 600, "explode_death": true,
                "collide_players": false,
                "elasticity_surfaces": { "metal": 1.25 },
                "explosion": { "damage": 0.0, "radius": 20.0 }
            }
        }
    });
    bri_weapons::Pack::from_json(&serde_json::to_vec(&pack).unwrap()).unwrap()
}

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn catalog() -> Arc<Catalog> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = Root(std::env::temp_dir().join(format!(
        "bri-item-hooks-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let dir = root.0.join("kit");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "schema_version": 1, "id": "kit", "version": "1.0.0", "api": 1,
        "name": "kit", "license": "CC0-1.0",
        "capabilities": ["damage", "player"],
        "provides": [
            { "kind": "behaviour", "id": "kit:behaviour/main", "file": "behaviour.json" },
            { "kind": "script", "id": "kit:script/main", "file": "main.rhai" }
        ]
    });
    std::fs::write(dir.join("package.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("behaviour.json"), behaviour().to_string()).unwrap();
    std::fs::write(dir.join("main.rhai"), SCRIPT).unwrap();
    let set = PackageSet {
        schema_version: 1,
        packages: vec![PackageEntry {
            id: "kit".into(),
            version: "1.0.0".into(),
            side: Side::Server,
            dir: "kit".into(),
            role: None,
        }],
    };
    Arc::new(Catalog::load(&root.0, &set, true).unwrap_or_else(|e| panic!("{e:#?}")))
}

struct Game {
    s: Session,
    seq: u64,
}
impl Game {
    fn new() -> Self {
        let ground = ColliderBuilder::cuboid(100.0, 0.5, 100.0)
            .translation(Vector::new(0.0, -0.5, 0.0))
            .user_data(u128::MAX);
        let mut s = Session::new(
            Simulation::new(
                World::new("Kit".into(), "kit".into(), vec![[1.0; 4]]),
                Definitions::default(),
                vec![ground],
            )
            .unwrap(),
        );
        s.set_weapon_pack(weapons()).unwrap();
        // Every item takes the fallback pickup box.
        s.set_item_bounds(BTreeMap::new()).unwrap();
        s.install_packages(catalog(), None).unwrap();
        Self { s, seq: 0 }
    }
    fn join(&mut self, at: Vec3) -> OwnerId {
        self.s.join("P".into(), at, true).unwrap()
    }
    fn send(&mut self, owner: OwnerId, command: Command) -> anyhow::Result<()> {
        self.seq += 1;
        self.s.command(owner, self.seq, command).map(drop)
    }
    fn run(&mut self, owner: OwnerId, command: &str, args: Vec<PackageArg>) -> anyhow::Result<()> {
        self.send(
            owner,
            Command::Package(PackageCommand {
                package: "kit".into(),
                command: command.into(),
                args,
            }),
        )
    }
    fn steps(&mut self, n: usize) {
        for _ in 0..n {
            self.s.step().unwrap();
        }
    }
    fn value(&self, key: &str) -> Value {
        self.s
            .package_state()
            .packages
            .get("kit")
            .and_then(|ns| ns.global.get(key).cloned())
            .unwrap_or(Value::Null)
    }
    fn drops(&self, item: &str) -> Vec<Vec3> {
        self.s
            .weapon_view()
            .drops
            .iter()
            .filter(|d| d.item == item)
            .map(|d| d.position)
            .collect()
    }
    fn holds(&self, owner: OwnerId, item: &str) -> bool {
        self.s.tool_inventories()[&owner]
            .slots
            .iter()
            .any(|s| s.as_deref() == Some(item))
    }
    fn diagnostics(&self) -> Vec<String> {
        self.s
            .package_diagnostics()
            .iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect()
    }
}
fn text(s: &str) -> PackageArg {
    PackageArg::String(s.into())
}
fn toss(item: &str, x: f32, z: f32) -> Vec<PackageArg> {
    vec![
        text(item),
        PackageArg::Float(x.into()),
        PackageArg::Float(z.into()),
    ]
}

fn fill_rounds(g: &mut Game, caller: OwnerId, filler: OwnerId, target: usize) {
    let mut count =
        g.s.command_event_budget_remaining()
            .checked_sub(target)
            .expect("target exceeds current event budget");
    while count > 0 {
        let chunk = count.min(512);
        let before = g.s.command_event_budget_remaining();
        g.run(
            caller,
            "fill_rounds",
            vec![
                PackageArg::Int(filler as i64),
                PackageArg::Int(chunk as i64),
            ],
        )
        .unwrap();
        let after = g.s.command_event_budget_remaining();
        assert_eq!(before - after, chunk);
        count -= chunk;
    }
    assert_eq!(g.s.command_event_budget_remaining(), target);
}

fn equipped_grant_game() -> (Game, OwnerId, OwnerId) {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    let filler = g.join(Vec3::new(10.0, 0.05, 10.0));
    g.steps(2);
    g.s.give_item(filler, "kit:weapon/mag").unwrap();
    (g, a, filler)
}

#[test]
fn an_owned_pickup_can_outlive_its_original_deadline_without_being_replaced() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(
        a,
        "bag",
        vec![PackageArg::Float(30.0), PackageArg::Float(30.0)],
    )
    .unwrap();
    g.steps(9 * 120);
    let before = g.s.weapon_view().drops[0].clone();
    g.run(
        a,
        "renew",
        vec![PackageArg::Int(before.id as i64), PackageArg::Int(3)],
    )
    .unwrap();
    let renewed = g.s.weapon_view().drops[0].clone();
    assert_eq!(renewed.id, before.id);
    assert_eq!(renewed.position, before.position);
    assert_eq!(renewed.velocity, before.velocity);
    assert_eq!(renewed.rotation, before.rotation);
    assert_eq!(renewed.scale, before.scale);
    assert_eq!(renewed.item, before.item);
    assert_eq!(renewed.source, before.source);
    assert!(renewed.expires > before.expires);
    g.steps(121);
    assert_eq!(
        g.s.weapon_view().drops[0].id,
        before.id,
        "survived its old deadline"
    );
    let at = g.s.weapon_view().drops[0].position;
    g.join(Vec3::new(at.x, 0.05, at.z));
    g.steps(4);
    assert!(g.drops("kit:weapon/ammo").is_empty());
    assert_eq!(g.value("rounds"), json!(25), "renewal retained pickup data");
    assert_eq!(g.value("collected"), json!(1));

    g.run(a, "toss", toss("kit:weapon/mine", -30.0, -30.0))
        .unwrap();
    let mine = g.s.weapon_view().drops[0].id;
    g.run(
        a,
        "renew",
        vec![PackageArg::Int(mine as i64), PackageArg::Int(1)],
    )
    .unwrap();
    g.steps(119);
    assert_eq!(g.s.weapon_view().drops[0].id, mine);
    g.steps(2);
    assert!(
        g.s.weapon_view().drops.is_empty(),
        "no renewal means ordinary expiry"
    );
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn renewing_a_drop_checks_ownership_and_keeps_the_bounded_lifetime() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "toss", toss("kit:weapon/mine", 30.0, 30.0))
        .unwrap();
    let own = g.s.weapon_view().drops[0].clone();
    for seconds in [-1, 0, 601] {
        let error = g
            .run(
                a,
                "renew",
                vec![PackageArg::Int(own.id as i64), PackageArg::Int(seconds)],
            )
            .unwrap_err();
        assert!(error.to_string().contains("1 to 600"), "{error:#}");
        assert_eq!(g.s.weapon_view().drops[0].expires, own.expires);
    }
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(2);
    let slot = g.s.tool_inventories()[&a].selected.unwrap();
    g.send(a, Command::DropTool { slot }).unwrap();
    let foreign =
        g.s.weapon_view()
            .drops
            .into_iter()
            .find(|d| d.item == "kit:weapon/gun")
            .unwrap();
    let error = g
        .run(
            a,
            "renew",
            vec![PackageArg::Int(foreign.id as i64), PackageArg::Int(60)],
        )
        .unwrap_err();
    assert!(error.to_string().contains("not one"), "{error:#}");
    assert_eq!(
        g.s.weapon_view()
            .drops
            .into_iter()
            .find(|d| d.id == foreign.id)
            .unwrap()
            .expires,
        foreign.expires,
        "the item's namespace does not grant ownership of a player's drop"
    );
    assert!(
        g.run(
            a,
            "renew",
            vec![PackageArg::Int(999_999), PackageArg::Int(60)]
        )
        .is_err()
    );
}

#[test]
fn on_pickup_uses_up_an_ammo_box_and_leaves_a_mine() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "toss", toss("kit:weapon/ammo", 0.0, 0.0)).unwrap();
    g.run(a, "toss", toss("kit:weapon/mine", 0.0, 0.0)).unwrap();
    assert_eq!(g.drops("kit:weapon/ammo").len(), 1);
    g.steps(4);
    // The ammo box went into the rules' count, not the player's tools.
    assert_eq!(g.value("rounds"), json!(10));
    assert!(g.drops("kit:weapon/ammo").is_empty());
    assert!(!g.holds(a, "kit:weapon/ammo"));
    // The mine stays where it lies, asked about while it is touched.
    let touches = g.value("touches").as_i64().unwrap();
    g.steps(4);
    assert_eq!(g.drops("kit:weapon/mine").len(), 1);
    assert!(!g.holds(a, "kit:weapon/mine"));
    assert!(g.value("touches").as_i64().unwrap() > touches);
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn an_item_a_rule_drops_carries_its_data_to_whoever_picks_it_up() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(
        a,
        "bag",
        vec![PackageArg::Float(0.0), PackageArg::Float(0.0)],
    )
    .unwrap();
    g.steps(4);
    assert_eq!(g.value("rounds"), json!(25));
    assert!(g.drops("kit:weapon/ammo").is_empty());
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn a_dropped_gun_keeps_what_on_drop_returned_for_its_next_holder() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(2);
    let slot = g.s.tool_inventories()[&a].selected.unwrap();
    g.send(a, Command::DropTool { slot }).unwrap();
    assert!(!g.holds(a, "kit:weapon/gun"));
    // Let it land, then someone else walks onto it.
    g.steps(360);
    let [at] = g.drops("kit:weapon/gun")[..] else {
        panic!("one dropped gun");
    };
    let b = g.join(Vec3::new(at.x, 0.05, at.z));
    g.steps(4);
    assert!(g.holds(b, "kit:weapon/gun"));
    assert_eq!(g.value("mag"), json!(7));
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn on_projectile_hit_hears_where_its_round_struck() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "shoot", vec![]).unwrap();
    g.steps(30);
    assert_eq!(
        g.value("hit"),
        json!(format!("map|{a}|kit:projectile/round|1.0"))
    );
}

#[test]
fn on_explosion_hears_a_blast_that_hurts_nobody_and_where_it_went_off() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "lob", vec![]).unwrap();
    g.steps(30);
    assert_eq!(g.value("boom"), json!(""), "still in flight");
    g.steps(600);
    let boom = g.value("boom");
    assert_eq!(
        boom,
        json!(format!("kit:projectile/blast|{a}|20.0|true")),
        "{boom}"
    );
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
    assert_eq!(
        g.value("blast_normal"),
        json!([null, null, null]),
        "a lifetime explosion has no current contact"
    );
}

#[test]
fn on_explosion_receives_the_actual_surface_normal_for_package_damage_rules() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "contact_blast", vec![]).unwrap();
    g.steps(120);
    assert!(
        g.value("boom")
            .as_str()
            .unwrap()
            .starts_with(&format!("kit:projectile/contact|{a}|20.0|"))
    );
    assert_eq!(g.value("blast_normal"), json!([0.0, 1.0, 0.0]));
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn take_item_and_the_player_view_of_tools_and_muzzle() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(12);
    g.run(a, "facts", vec![]).unwrap();
    // The default hammer, wrench and printer first, then the gun.
    assert_eq!(g.value("tools"), json!(5));
    assert_eq!(g.value("gun_slot"), json!(3));
    // The host fires from the eye.
    assert_eq!(g.value("muzzle"), json!(0.0));
    g.run(a, "take", vec![text("kit:weapon/gun")]).unwrap();
    assert!(!g.holds(a, "kit:weapon/gun"));
    assert!(!g.s.weapon_view().images.contains_key(&a), "put away");
    g.run(a, "facts", vec![]).unwrap();
    assert_eq!(g.value("gun_slot"), json!(-1));
}

#[test]
fn tool_only_commands_run_from_the_gun_and_the_cancel_key_not_from_chat() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    // Typed, they are refused.
    for command in ["fire", "mode"] {
        let error = format!("{:#}", g.run(a, command, vec![]).unwrap_err());
        assert!(error.contains("run by its tool"), "{error}");
    }
    // The cancel key with nothing in hand does nothing.
    g.send(a, Command::CancelBrick).unwrap();
    assert_eq!(g.value("mode"), json!(0));
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(12);
    g.send(a, Command::WeaponTrigger { down: true }).unwrap();
    g.steps(2);
    g.send(a, Command::WeaponTrigger { down: false }).unwrap();
    g.steps(20);
    assert_eq!(g.value("fired"), json!(1));
    g.send(a, Command::CancelBrick).unwrap();
    assert_eq!(g.value("mode"), json!(1));
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

/// Playtest (v0.1.12): a mini-game death dropped an item through an Add-On
/// rule, and every client left with "Invalid item drop view": an item the
/// world puts down has no thrower, which the clients' check refused.
#[test]
fn an_item_a_rule_drops_is_one_every_client_accepts() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "toss", toss("kit:weapon/gun", 3.0, 3.0)).unwrap();
    let view = g.s.weapon_view();
    assert_eq!(view.drops.len(), 1);
    assert_eq!(view.drops[0].source, bri_weapons::ActorId::NOBODY);
    view.validate(&g.s.names()).unwrap();
    g.steps(4);
    g.s.weapon_view().validate(&g.s.names()).unwrap();
}

/// `on_pickup` is the attempt and `on_collected` the result: an ammo box
/// used up where it lies and a dropped gun taken are collected once each;
/// a mine left alone, and a touch with no room, are not.
#[test]
fn on_collected_runs_once_per_item_really_taken() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "toss", toss("kit:weapon/ammo", 0.0, 0.0)).unwrap();
    g.run(a, "toss", toss("kit:weapon/mine", 0.0, 0.0)).unwrap();
    g.steps(4);
    assert_eq!(g.value("collected"), json!(1), "the ammo box, used up");
    assert_eq!(g.value("collected_from"), json!("drop"));
    g.steps(4);
    assert_eq!(
        g.value("collected"),
        json!(1),
        "the mine is left, not collected"
    );
    // A full set of tools: the gun lying there is touched, not taken.
    g.run(a, "fill", vec![]).unwrap();
    g.steps(1);
    assert!(g.s.tool_inventories()[&a].slots.iter().all(Option::is_some));
    g.run(a, "toss", toss("kit:weapon/gun", 0.0, 0.0)).unwrap();
    g.steps(4);
    assert!(!g.holds(a, "kit:weapon/gun"));
    assert_eq!(g.value("collected"), json!(1));
    // Someone with room takes a gun lying elsewhere: collected once more.
    g.run(a, "toss", toss("kit:weapon/gun", 4.0, 4.0)).unwrap();
    let b = g.join(Vec3::new(4.0, 0.05, 4.0));
    g.steps(4);
    assert!(g.holds(b, "kit:weapon/gun"));
    assert_eq!(g.value("collected"), json!(2));
    // `fill` gave more than fits: those warnings are the only ones.
    assert!(
        g.diagnostics()
            .iter()
            .all(|d| d == "op.failed: Inventory full"),
        "{:?}",
        g.diagnostics()
    );
}

/// A shop charges only for what it hands over: with no room for the item
/// the `require`d give is refused before anything is kept, so the player
/// keeps their bits and the sale is not counted; with room both happen.
#[test]
fn a_required_operation_that_cannot_be_done_keeps_the_call_from_taking_effect() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "fill", vec![]).unwrap();
    g.steps(1);
    // The refusal is the command's reply, so the player hears why.
    let refusal = g.run(a, "buy", vec![text("kit:weapon/gun")]).unwrap_err();
    assert!(
        refusal.to_string().contains("tools are full"),
        "{refusal:#}"
    );
    g.steps(1);
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(
        g.value("bits"),
        json!(10),
        "not charged for a gun never received"
    );
    assert_eq!(g.value("sales"), json!(0));
    assert!(!g.holds(a, "kit:weapon/gun"));
    let refused: Vec<String> = g
        .diagnostics()
        .into_iter()
        .filter(|d| d.starts_with("op.required"))
        .collect();
    assert_eq!(refused.len(), 1, "{:?}", g.diagnostics());
    assert!(refused[0].contains("give_item") && refused[0].contains("tools are full"));
    // Selling what you do not have pays nothing.
    assert!(g.run(a, "sell", vec![text("kit:weapon/gun")]).is_err());
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(10));
    // With room, the purchase goes through and is counted.
    let b = g.join(Vec3::new(5.0, 0.05, 0.0));
    g.steps(2);
    g.run(b, "buy", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(1);
    g.run(b, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(5));
    assert_eq!(g.value("sales"), json!(1));
    assert!(g.holds(b, "kit:weapon/gun"));
    // Selling it back pays, and takes it.
    g.run(b, "sell", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(1);
    g.run(b, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(10));
    assert!(!g.holds(b, "kit:weapon/gun"));
    // `require` of something no operation returned is a script error.
    let error = g.run(b, "bad_require", vec![]).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("require takes what an operation function returned"),
        "{error:#}"
    );
}

#[test]
fn a_use_only_item_is_left_by_walking_and_taken_by_a_rules_pick_up() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(30.0, 0.05, 30.0));
    g.steps(2);
    g.run(a, "toss", toss("kit:weapon/crate", 30.0, 30.0))
        .unwrap();
    g.steps(60);
    let crate_id = g.drops("kit:weapon/crate");
    assert_eq!(crate_id.len(), 1, "walking onto it takes nothing");
    g.run(
        a,
        "grab",
        vec![PackageArg::Int(g.s.weapon_view().drops[0].id as i64)],
    )
    .unwrap();
    g.steps(2);
    assert!(g.drops("kit:weapon/crate").is_empty(), "the rule took it");
    assert!(g.diagnostics().is_empty(), "{:?}", g.diagnostics());
}

#[test]
fn required_inventory_operations_reserve_shared_slots_before_charging() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    for n in 1..=8 {
        if g.s.tool_inventories()[&a]
            .slots
            .iter()
            .filter(|slot| slot.is_none())
            .count()
            <= 1
        {
            break;
        }
        g.s.give_item(a, &format!("kit:weapon/f{n}")).unwrap();
    }
    let before = g.s.tool_inventories()[&a].slots.clone();
    assert_eq!(before.iter().filter(|slot| slot.is_none()).count(), 1);
    let refusal = g.run(a, "buy_pair", vec![]).unwrap_err();
    assert!(
        refusal.to_string().contains("tools are full"),
        "{refusal:#}"
    );
    assert_eq!(g.s.tool_inventories()[&a].slots, before);
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(10));
    assert_eq!(g.value("sales"), json!(0));

    let filler = before
        .iter()
        .flatten()
        .find(|item| item.starts_with("kit:weapon/f"))
        .unwrap()
        .clone();
    g.run(a, "take", vec![text(&filler)]).unwrap();
    g.run(a, "buy_pair", vec![]).unwrap();
    assert!(g.holds(a, "kit:weapon/gun") && g.holds(a, "kit:weapon/mine"));
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(5));
    assert_eq!(g.value("sales"), json!(1));

    // A full inventory may sell an unmounted item then take a replacement:
    // reservation follows the actual ordered slot mutations.
    assert!(g.s.tool_inventories()[&a].slots.iter().all(Option::is_some));
    g.run(a, "trade", vec![]).unwrap();
    assert!(!g.holds(a, "kit:weapon/gun") && g.holds(a, "kit:weapon/ammo"));
}

#[test]
fn selected_held_item_trade_and_failed_replacement_are_atomic() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(2);
    g.run(a, "selected_trade", vec![text("kit:weapon/ammo")])
        .unwrap();
    assert!(g.holds(a, "kit:weapon/ammo"));
    assert!(!g.holds(a, "kit:weapon/gun"));
    assert_eq!(g.s.tool_inventories()[&a].selected, None);
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(5));
    assert_eq!(g.value("sales"), json!(1));

    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.steps(2);
    let before_inventory = g.s.tool_inventories()[&a].clone();
    let before_images = g.s.weapon_view().images.clone();
    g.run(a, "bits", vec![]).unwrap();
    let before_bits = g.value("bits");
    let before_sales = g.value("sales");
    let error = g
        .run(a, "selected_trade", vec![text("kit:weapon/nope")])
        .unwrap_err();
    assert!(error.to_string().contains("op.required"), "{error:#}");
    assert_eq!(g.s.tool_inventories()[&a], before_inventory);
    assert_eq!(g.s.weapon_view().images, before_images);
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), before_bits);
    assert_eq!(g.value("sales"), before_sales);

    fn fill_events(
        g: &mut Game,
        caller: OwnerId,
        filler: OwnerId,
        owner: OwnerId,
        slot: usize,
        target: usize,
    ) {
        let initial = g.s.command_event_budget_remaining();
        let mut count = initial
            .checked_sub(target)
            .expect("target exceeds initial budget");
        while count > 0 {
            let chunk = count.min(512);
            let before = g.s.command_event_budget_remaining();
            g.run(
                caller,
                "fill_events",
                vec![
                    PackageArg::Int(filler as i64),
                    PackageArg::Int(chunk as i64),
                ],
            )
            .unwrap();
            let after = g.s.command_event_budget_remaining();
            assert_eq!(before - after, chunk);
            assert_eq!(g.s.tool_inventories()[&owner].selected, Some(slot));
            if chunk % 2 == 0 {
                assert!(
                    !g.s.weapon_view()
                        .images
                        .get(&filler)
                        .is_some_and(|images| { images.iter().any(|image| image.hand == 2) })
                );
            }
            count -= chunk;
        }
        assert_eq!(g.s.command_event_budget_remaining(), target);
        assert_eq!(g.s.tool_inventories()[&owner].selected, Some(slot));
    }

    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.s.give_item(a, "kit:weapon/mine").unwrap();
    g.steps(2);
    let filler = g.join(Vec3::new(10.0, 0.05, 10.0));
    g.steps(2);
    let slot = g.s.tool_inventories()[&a].selected.unwrap();
    fill_events(&mut g, a, filler, a, slot, 2);
    g.run(a, "mount_gun_left", vec![]).unwrap();
    assert_eq!(g.s.command_event_budget_remaining(), 1);
    assert_eq!(g.s.tool_inventories()[&a].selected, Some(slot));
    let before_inventory = g.s.tool_inventories()[&a].clone();
    let before_view = g.s.weapon_view();
    g.run(a, "bits", vec![]).unwrap();
    let before_bits = g.value("bits");
    let before_sales = g.value("sales");
    g.s.take_private_notices();
    let error = g
        .run(
            a,
            "double_take",
            vec![text("kit:weapon/gun"), text("kit:weapon/mine")],
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("Command event budget"),
        "{error:#}"
    );
    assert_eq!(g.s.tool_inventories()[&a], before_inventory);
    assert_eq!(g.s.weapon_view(), before_view);
    assert!(g.s.take_private_notices().is_empty());
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), before_bits);
    assert_eq!(g.value("sales"), before_sales);
    assert_eq!(g.s.command_event_budget_remaining(), 1);

    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    g.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    g.s.give_item(a, "kit:weapon/mine").unwrap();
    g.steps(2);
    let filler = g.join(Vec3::new(10.0, 0.05, 10.0));
    g.steps(2);
    let slot = g.s.tool_inventories()[&a].selected.unwrap();
    fill_events(&mut g, a, filler, a, slot, 2);
    g.run(
        a,
        "double_take",
        vec![text("kit:weapon/mine"), text("kit:weapon/gun")],
    )
    .unwrap();
    assert!(!g.holds(a, "kit:weapon/gun") && !g.holds(a, "kit:weapon/mine"));
    assert_eq!(g.s.tool_inventories()[&a].selected, None);
    assert_eq!(g.s.command_event_budget_remaining(), 0);
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(5));
    assert_eq!(g.value("sales"), json!(1));
}

#[test]
fn selected_take_event_count_matches_real_event_delta() {
    fn assert_delta(g: &mut Game, owner: OwnerId, slot: usize, expected: usize) {
        assert_eq!(g.s.tool_inventories()[&owner].selected, Some(slot));
        assert_eq!(g.s.selected_take_event_count(owner, slot), expected);
        let before = g.s.command_event_budget_remaining();
        g.run(owner, "take", vec![text("kit:weapon/gun")]).unwrap();
        let after = g.s.command_event_budget_remaining();
        assert_eq!(before - after, expected);
    }

    let mut ordinary = Game::new();
    let a = ordinary.join(Vec3::new(0.0, 0.05, 0.0));
    ordinary.steps(2);
    ordinary
        .run(a, "give", vec![text("kit:weapon/gun")])
        .unwrap();
    ordinary.steps(2);
    let slot = ordinary.s.tool_inventories()[&a].selected.unwrap();
    assert_delta(&mut ordinary, a, slot, 2);

    let mut kept = Game::new();
    let a = kept.join(Vec3::new(0.0, 0.05, 0.0));
    kept.steps(2);
    kept.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    kept.steps(2);
    kept.run(a, "keep_gun_left", vec![]).unwrap();
    let slot = kept.s.tool_inventories()[&a].selected.unwrap();
    assert_delta(&mut kept, a, slot, 4);

    let mut dual = Game::new();
    let a = dual.join(Vec3::new(0.0, 0.05, 0.0));
    dual.steps(2);
    dual.run(a, "give", vec![text("kit:weapon/gun")]).unwrap();
    dual.steps(2);
    dual.run(a, "mount_gun_left", vec![]).unwrap();
    let slot = dual.s.tool_inventories()[&a].selected.unwrap();
    assert_delta(&mut dual, a, slot, 3);
}

#[test]
fn required_equipped_grant_at_zero_events_does_not_insert() {
    let (mut g, a, filler) = equipped_grant_game();
    fill_rounds(&mut g, a, filler, 0);

    // Drain setup notices; the refused call must not publish any events.
    let _ = g.s.take_private_notices();
    let before_inventory = g.s.tool_inventories()[&a].clone();
    let before_selected = before_inventory.selected;
    let before_view = g.s.weapon_view();
    let before_package = g.s.package_state();
    let before_revision = g.s.package_state_revision();
    let before_bits = g.value("bits");
    let before_sales = g.value("sales");
    assert!(before_inventory.slots.iter().any(Option::is_none));

    let error = g
        .run(a, "buy_equipped", vec![text("kit:weapon/gun")])
        .unwrap_err();
    assert!(
        error.to_string().contains("Command event budget"),
        "{error:#}"
    );
    assert_eq!(g.s.tool_inventories()[&a], before_inventory);
    assert_eq!(g.s.tool_inventories()[&a].selected, before_selected);
    assert_eq!(g.s.weapon_view(), before_view);
    assert_eq!(g.s.package_state(), before_package);
    assert_eq!(g.s.package_state_revision(), before_revision);
    assert_eq!(g.value("bits"), before_bits);
    assert_eq!(g.value("sales"), before_sales);
    assert!(g.s.take_private_notices().is_empty());
    assert_eq!(g.s.command_event_budget_remaining(), 0);

    let direct_error = g.s.give_tool(a, "kit:weapon/gun", true).unwrap_err();
    assert!(
        direct_error.to_string().contains("Command event budget"),
        "{direct_error:#}"
    );
    assert_eq!(g.s.tool_inventories()[&a], before_inventory);
    assert_eq!(g.s.tool_inventories()[&a].selected, before_selected);
    assert_eq!(g.s.weapon_view(), before_view);
    assert!(g.s.take_private_notices().is_empty());
    assert_eq!(g.s.command_event_budget_remaining(), 0);
}

#[test]
fn required_equipped_grant_at_one_event_still_succeeds() {
    let (mut g, a, filler) = equipped_grant_game();
    fill_rounds(&mut g, a, filler, 1);
    assert!(g.s.tool_inventories()[&a].slots.iter().any(Option::is_none));

    g.run(a, "buy_equipped", vec![text("kit:weapon/gun")])
        .unwrap();
    let inventory = g.s.tool_inventories()[&a].clone();
    let slot = inventory
        .slots
        .iter()
        .position(|item| item.as_deref() == Some("kit:weapon/gun"))
        .expect("granted gun");
    assert_eq!(inventory.selected, Some(slot));
    g.run(a, "bits", vec![]).unwrap();
    assert_eq!(g.value("bits"), json!(5));
    assert_eq!(g.value("sales"), json!(1));
}

#[test]
fn direct_give_tool_at_one_event_still_succeeds() {
    let (mut g, a, filler) = equipped_grant_game();
    fill_rounds(&mut g, a, filler, 1);
    g.s.give_tool(a, "kit:weapon/gun", true).unwrap();
    let inventory = g.s.tool_inventories()[&a].clone();
    let slot = inventory
        .slots
        .iter()
        .position(|item| item.as_deref() == Some("kit:weapon/gun"))
        .expect("granted gun");
    assert_eq!(inventory.selected, Some(slot));
}

#[test]
fn placing_on_an_unknown_mover_never_publishes_a_loose_drop() {
    let mut g = Game::new();
    let a = g.join(Vec3::new(0.0, 0.05, 0.0));
    g.steps(2);
    let before = g.s.weapon_view().drops.len();
    assert!(
        g.run(a, "require_missing_mover", vec![])
            .unwrap_err()
            .to_string()
            .contains("No map mover")
    );
    assert_eq!(g.s.weapon_view().drops.len(), before);
    g.run(a, "place_missing_mover", vec![]).unwrap();
    assert_eq!(g.s.weapon_view().drops.len(), before);
}
