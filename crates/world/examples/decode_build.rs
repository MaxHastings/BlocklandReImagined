//! Temporary debug helper: decode a native or JSON world file and dump brick stats.
use std::path::PathBuf;

fn main() {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    assert!(
        args.len() == 2,
        "usage: decode_build <world-file> <out.json>"
    );
    let build = bri_world::persistence::load_startup(&args[0]).expect("decode world file");
    let bricks = &build.world.bricks;
    let mut by_def = std::collections::BTreeMap::<String, usize>::new();
    for b in bricks.values() {
        if let bri_world::ContentRef::Resolved(id) = &b.definition {
            *by_def.entry(id.clone()).or_default() += 1;
        }
    }
    let out = serde_json::json!({
        "total": bricks.len(),
        "unloaded": build.world.unloaded.len(),
        "by_definition": by_def,
    });
    std::fs::write(&args[1], serde_json::to_string_pretty(&out).unwrap()).expect("write out");
    println!(
        "decoded {} bricks ({} unloaded) -> {}",
        bricks.len(),
        build.world.unloaded.len(),
        args[1].display()
    );
}
