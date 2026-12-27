//! Wire cost of a real converted world: the MessagePack codec against the
//! JSON encoding it replaced, and the cost of copying a replica world.
//! Run: BRI_BENCH_WORLD=<path to .world.json> cargo test --release -p bri-net
//!      --test wire_benchmark -- --ignored --nocapture
use anyhow::{Context, Result};
use bri_net::protocol::{PublicWorld, public_bricks};
use std::io::Read;
use std::time::Instant;

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "needs a converted world named by BRI_BENCH_WORLD"]
fn world_checkpoint_wire_cost() -> Result<()> {
    let path = std::env::var("BRI_BENCH_WORLD").context("Set BRI_BENCH_WORLD")?;
    let world = bri_world::persistence::load(std::path::Path::new(&path))?;
    let start = Instant::now();
    let public = PublicWorld {
        name: world.name.clone(),
        map_id: world.map_id.clone(),
        palette: world.palette.clone(),
        bricks: public_bricks(&world.bricks),
    };
    let snapshot = ms(start);
    let start = Instant::now();
    let json = serde_json::to_vec(&public)?;
    let json_packed = zstd::stream::encode_all(json.as_slice(), 3)?;
    let json_encode = ms(start);
    let start = Instant::now();
    let mut raw = Vec::new();
    zstd::stream::read::Decoder::new(json_packed.as_slice())?.read_to_end(&mut raw)?;
    let _: PublicWorld = serde_json::from_slice(&raw)?;
    let json_decode = ms(start);

    let start = Instant::now();
    let frame = bri_net::codec::encode(&public)?;
    let wire_encode = ms(start);
    let start = Instant::now();
    let decoded: PublicWorld = bri_net::codec::decode(&frame)?;
    let wire_decode = ms(start);
    assert_eq!(decoded, public);
    let raw_wire = bri_net::codec::encode_request(&public, bri_net::codec::MAX_DECODED)?;

    let start = Instant::now();
    let _ = serde_json::to_vec(&public)?;
    let json_raw = ms(start);
    let start = Instant::now();
    let _ = bri_net::codec::encode_request(&public, bri_net::codec::MAX_DECODED)?;
    let wire_raw = ms(start);
    eprintln!("  Serialization only: JSON {json_raw:.1} ms, MessagePack {wire_raw:.1} ms");
    let mut replica = public.clone();
    let start = Instant::now();
    let mut copies = Vec::new();
    for n in 0..20_u64 {
        let brick = replica.bricks.get_min().unwrap().1.clone();
        replica.bricks.insert(u64::MAX - n, brick);
        copies.push(replica.clone());
    }
    let clone = ms(start) / 20.0;
    drop(copies);
    let start = Instant::now();
    let visible = replica.bricks.values().filter(|b| b.visible).count();
    let iterate = ms(start);
    assert!(visible > 0);
    eprintln!(
        "{} bricks\n  JSON: {} raw / {} zstd bytes, encode {json_encode:.1} ms, decode {json_decode:.1} ms\n  MessagePack: {} raw / {} zstd bytes, encode {wire_encode:.1} ms, decode {wire_decode:.1} ms\n  Checkpoint snapshot: {snapshot:.2} ms, replica edit + snapshot: {clone:.3} ms, full iteration: {iterate:.2} ms",
        public.bricks.len(),
        json.len(),
        json_packed.len(),
        raw_wire.len(),
        frame.len(),
    );
    Ok(())
}

/// Actual authored source records: compare the previous clone-and-clear
/// projection against the allocation-free bound / explicit public copy.
#[test]
#[ignore = "needs a converted world named by BRI_BENCH_WORLD"]
fn authored_public_projection_matched_cost() -> Result<()> {
    let path = std::env::var("BRI_BENCH_WORLD").context("Set BRI_BENCH_WORLD")?;
    let world = bri_world::persistence::load(std::path::Path::new(&path))?;
    let private = world
        .bricks
        .values()
        .filter(|b| !b.source_records.is_empty())
        .count();
    assert!(private > 0, "benchmark must exercise actual source records");
    for brick in world.bricks.values() {
        let mut old = brick.clone();
        old.source_records.clear();
        assert_eq!(old, bri_net::protocol::public_brick(brick));
        assert_eq!(old.stored_bound(), brick.public_stored_bound());
    }
    let mut old_times = Vec::new();
    let mut new_times = Vec::new();
    let run = |old: bool| {
        let start = Instant::now();
        let mut bound = 0;
        for brick in world.bricks.values() {
            let public = if old {
                let mut b = brick.clone();
                b.source_records.clear();
                bound += b.stored_bound();
                let mut b = brick.clone();
                b.source_records.clear();
                b
            } else {
                bound += brick.public_stored_bound();
                bri_net::protocol::public_brick(brick)
            };
            std::hint::black_box(public);
        }
        (ms(start), bound)
    };
    for i in 0..7 {
        let ((old_ms, old_bound), (new_ms, new_bound)) = if i % 2 == 0 {
            (run(true), run(false))
        } else {
            let new = run(false);
            (run(true), new)
        };
        assert_eq!(old_bound, new_bound);
        old_times.push(old_ms);
        new_times.push(new_ms);
    }
    eprintln!(
        "authored public projection: {} bricks, {private} private-record bricks, old={old_times:?} new={new_times:?}",
        world.bricks.len()
    );
    Ok(())
}
