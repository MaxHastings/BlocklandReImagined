//! TEMPORARY debug probe (delete after use): stream-load a world.json save
//! through the live server's load pipeline on an empty slate and report which
//! bricks are missing from the result.
use anyhow::{Context, Result};
use bri_net::client::Client;
use bri_net::server::{self, ServerOptions};
use bri_sim::session::{Command, Reply, Session};
use glam::Vec3;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if args.len() != 3 {
        eprintln!("Usage: descent_load_probe <content-root> <save-file> <report.json>");
        return Ok(());
    }
    let content_root = &args[0];
    let packages = bri_package::packages::PackageSet::load_root(content_root)?;
    let world = bri_net::dedicated::blank_world(content_root, "slate")?;
    let dedicated = bri_net::dedicated::load_packages(content_root, &packages, world)?;
    let client_packages = dedicated.environment.client_packages();
    let server = server::start(
        dedicated.session,
        ServerOptions {
            bind: "127.0.0.1:0".parse()?,
            environment: dedicated.environment,
            spawn_points: dedicated.spawn_points,
            certificate: None,
            map_loader: None,
            packages: None,
        },
    )?;
    let mut host = Client::connect_with_host(
        server.address,
        &server.certificate,
        "Host".into(),
        client_packages,
        None,
        Some(server.host_token.clone()),
    )
    .await?;

    let original = bri_world::persistence::load_startup(&args[1])?;
    let total = original.world.bricks.len();
    println!("save has {total} bricks");
    let build = bri_world::build::SavedBuild::capture(&original.world, true, true)?;
    host.command(Command::LoadBuild {
        build: Box::new(build),
        ownership: true,
    })
    .await?;

    // Pump until the brick count has been stable for a full second.
    let start = Instant::now();
    let mut last_count = 0usize;
    let mut stable_since = Instant::now();
    loop {
        host.receive().await?;
        let count = host.replica.world.bricks.len();
        if count != last_count {
            last_count = count;
            stable_since = Instant::now();
            println!("  ...{count} bricks in");
        } else if count > 0 && stable_since.elapsed() > Duration::from_secs(2) {
            break;
        }
        if start.elapsed() > Duration::from_secs(300) {
            anyhow::bail!("load did not settle in 300 s");
        }
    }
    println!(
        "settled at {last_count} bricks after {:.1} s",
        start.elapsed().as_secs_f64()
    );

    let Reply::Saved(saved) = host
        .command(Command::SaveBuild {
            events: true,
            ownership: true,
        })
        .await?
    else {
        anyhow::bail!("Missing save reply")
    };
    drop(host);
    server.stop().await?;

    // Compare by (definition, position, turns).
    let mut have = std::collections::HashMap::<(String, [i64; 3], u8), usize>::new();
    for b in saved.world.bricks.values() {
        if let bri_world::ContentRef::Resolved(id) = &b.definition {
            *have
                .entry((id.clone(), round3(b.position), b.quarter_turns))
                .or_insert(0) += 1;
        }
    }
    let mut missing_by_def = std::collections::BTreeMap::<String, usize>::new();
    let mut named_missing = Vec::new();
    let mut all_missing = Vec::new();
    for (id, b) in &original.world.bricks {
        if let bri_world::ContentRef::Resolved(def) = &b.definition {
            let k = (def.clone(), round3(b.position), b.quarter_turns);
            match have.get_mut(&k) {
                Some(n) if *n > 0 => *n -= 1,
                _ => {
                    *missing_by_def.entry(def.clone()).or_insert(0) += 1;
                    all_missing.push(serde_json::json!({"id": *id, "def": def, "pos": b.position, "turns": b.quarter_turns, "name": b.name}));
                    if let Some(name) = &b.name {
                        named_missing.push((*id as u64, name.clone(), def.clone()));
                    }
                }
            }
        }
    }
    let report = serde_json::json!({
        "save_bricks": total,
        "loaded_bricks": saved.world.bricks.len(),
        "missing_count": missing_by_def.values().sum::<usize>(),
        "missing_by_definition": missing_by_def,
        "named_missing": named_missing.iter().map(|(i, n, d)| serde_json::json!({"id": i, "name": n, "def": d})).collect::<Vec<_>>(),
        "all_missing": all_missing,
    });
    std::fs::write(&args[2], serde_json::to_vec_pretty(&report)?)?;
    println!(
        "done: {} loaded of {} ({} missing by position match)",
        saved.world.bricks.len(),
        total,
        report["missing_count"]
    );
    Ok(())
}

fn round3(p: [f32; 3]) -> [i64; 3] {
    [
        (p[0] * 10.0).round() as i64,
        (p[1] * 10.0).round() as i64,
        (p[2] * 10.0).round() as i64,
    ]
}
