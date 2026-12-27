use anyhow::{Context, Result, ensure};
use bri_content::shape::Shape;
use bri_vehicles::schema::*;
use bri_vehicles_import::*;
use regex::Regex;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const MAX_MEMBER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_IMPORT_BYTES: usize = 256 * 1024 * 1024;

/// All manifest references are literal portable paths, before any read or
/// write. The same package path policy rejects Windows device/ADS aliases.
fn mapped_asset(maps: &Path, file: &str) -> Result<(PathBuf, String)> {
    let input = bri_package::path::inside(maps, file).map_err(anyhow::Error::msg)?;
    let output = format!("models/{file}");
    if let Some(problem) = bri_package::path::problem(&output) {
        anyhow::bail!("unsafe output asset {output}: {problem}");
    }
    Ok((input, output))
}

fn fresh_output(out: &Path, sources: &[&Path]) -> Result<PathBuf> {
    let absolute = std::path::absolute(out)?;
    let raw_parent = absolute.parent().context("output parent")?;
    for ancestor in raw_parent.ancestors() {
        ensure!(
            !bri_files::is_link(&std::fs::symlink_metadata(ancestor)?),
            "linked output parent {}",
            ancestor.display()
        );
    }
    let parent = raw_parent.canonicalize()?;
    let name = absolute
        .file_name()
        .and_then(|n| n.to_str())
        .context("output name")?;
    let out = bri_package::path::inside(&parent, name).map_err(anyhow::Error::msg)?;
    let compare = |p: &Path| {
        #[cfg(windows)]
        {
            PathBuf::from(p.to_string_lossy().to_lowercase())
        }
        #[cfg(not(windows))]
        {
            p.to_path_buf()
        }
    };
    for source in sources {
        ensure!(
            !compare(&out).starts_with(compare(source)),
            "output must stay outside source roots"
        );
    }
    ensure!(!out.exists(), "output already exists; use fresh version");
    Ok(out)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 4,
        "usage: bri-vehicles-import VANILLA_ROOT MAPS_PASS OUTPUT_NEW_DIRECTORY"
    );
    let root = Path::new(&args[1]).canonicalize()?;
    let maps = Path::new(&args[2]).canonicalize()?;
    let out = fresh_output(Path::new(&args[3]), &[&root, &maps])?;
    let packages = [
        "Vehicle_Ball",
        "Vehicle_Flying_Wheeled_Jeep",
        "Vehicle_Horse",
        "Vehicle_Jeep",
        "Vehicle_Magic_Carpet",
        "Vehicle_Pirate_Cannon",
        "Vehicle_Rowboat",
        "Vehicle_Tank",
        "Item_Skis",
    ];
    let db = Regex::new(r"(?is)datablock\s+\w+\s*\(\s*(\w+)(?:\s*:\s*\w+)?\s*\)\s*\{(.*?)\};")?;
    let fields = Regex::new(r"(?m)(\w+(?:\[\d+\])?)\s*=\s*([^;]+);")?;
    let comments = Regex::new(r"//[^\n]*")?;
    let mut blocks = BTreeMap::new();
    let mut files = BTreeMap::new();
    let mut imported_bytes = 0usize;
    for package in packages {
        let archive_path = bri_package::path::inside(&root, &format!("Add-Ons/{package}.zip"))
            .map_err(anyhow::Error::msg)?;
        let mut zip = zip::ZipArchive::new(fs::File::open(&archive_path)?)?;
        ensure!(zip.len() <= 65536, "archive entry budget exceeded");
        for i in 0..zip.len() {
            let entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            ensure!(entry.size() <= MAX_MEMBER_BYTES, "oversized archive member");
            let name = entry.name().replace('\\', "/");
            let virtual_name = format!("Add-Ons/{package}/{name}");
            ensure!(
                bri_package::path::problem(&virtual_name).is_none(),
                "unsafe archive member {virtual_name}"
            );
            let bytes = bri_files::read_bounded(entry, MAX_MEMBER_BYTES)?;
            imported_bytes = imported_bytes
                .checked_add(bytes.len())
                .context("import size overflow")?;
            ensure!(
                imported_bytes <= MAX_IMPORT_BYTES,
                "aggregate archive byte budget exceeded"
            );
            if name.to_lowercase().ends_with(".cs") {
                let text = String::from_utf8_lossy(&bytes).replace('\r', "");
                let clean = comments.replace_all(&text, "");
                for cap in db.captures_iter(&clean) {
                    let name = cap[1].to_string();
                    let mut values = BTreeMap::new();
                    for f in fields.captures_iter(&cap[2]) {
                        values.insert(
                            f[1].to_lowercase(),
                            f[2].trim().trim_matches('"').to_string(),
                        );
                    }
                    let line = clean[..cap.get(0).unwrap().start()]
                        .bytes()
                        .filter(|x| *x == b'\n')
                        .count()
                        + 1;
                    blocks.insert(
                        name.to_lowercase(),
                        Block {
                            package: package.into(),
                            fields: values,
                            evidence: Evidence {
                                source: virtual_name.clone(),
                                sha256: hash(&bytes),
                                line,
                                subject: name,
                            },
                        },
                    );
                }
            }
            let key = virtual_name.to_ascii_lowercase();
            ensure!(
                !files.contains_key(&key),
                "duplicate archive member {virtual_name}"
            );
            files.insert(key, (virtual_name, bytes));
        }
    }
    let manifest_path =
        bri_package::path::inside(&maps, "manifest.json").map_err(anyhow::Error::msg)?;
    let manifest: Value = serde_json::from_slice(&bri_files::read_file_bounded(
        &manifest_path,
        MAX_MEMBER_BYTES,
    )?)?;
    let records = manifest["records"].as_array().context("records")?;
    let mut assets = vec![];
    let mut models = BTreeMap::<String, (String, Shape)>::new();
    let mut pending = Vec::<(String, Vec<u8>)>::new();
    for r in records {
        let Some(v) = r["virtual_path"].as_str() else {
            continue;
        };
        if !packages.iter().any(|p| {
            v.to_lowercase()
                .starts_with(&format!("add-ons/{}/", p.to_lowercase()))
        }) {
            continue;
        }
        let Some(file) = r["output"].as_str() else {
            continue;
        };
        if bri_gltf::is_model_file(file) || file.ends_with(".clips.json") {
            let (input, path) = mapped_asset(&maps, file)?;
            let bytes = bri_files::read_file_bounded(&input, MAX_MEMBER_BYTES)?;
            imported_bytes = imported_bytes
                .checked_add(bytes.len())
                .context("import size overflow")?;
            ensure!(
                imported_bytes <= MAX_IMPORT_BYTES,
                "aggregate import byte budget exceeded"
            );
            if bri_gltf::is_model_file(file) {
                let shape: Shape = bri_gltf::read_model(&bytes)?;
                models.insert(v.to_lowercase(), (path.clone(), shape));
            }
            assets.push(Asset {
                source_sha256: r["source_sha256"].as_str().context("source hash")?.into(),
                package: None,
                virtual_path: v.into(),
                path: path.clone(),
                sha256: hash(&bytes),
                kind: if file.ends_with(".clips.json") {
                    "animation"
                } else {
                    "model"
                }
                .into(),
            });
            pending.push((path, bytes));
        }
    }
    for (v, bytes) in files.values() {
        if [".png", ".jpg"]
            .iter()
            .any(|x| v.to_lowercase().ends_with(x))
        {
            let ext = Path::new(v).extension().unwrap().to_string_lossy();
            let path = format!("textures/{}.{}", hash(bytes), ext);
            assets.push(Asset {
                source_sha256: hash(bytes),
                package: None,
                virtual_path: v.clone(),
                path: path.clone(),
                sha256: hash(bytes),
                kind: "texture".into(),
            });
            pending.push((path, bytes.clone()));
        }
    }
    let entries = [
        ("BallVehicle", Family::Ball),
        ("FlyingWheeledJeepVehicle", Family::Wheeled),
        ("HorseArmor", Family::Horse),
        ("JeepVehicle", Family::Wheeled),
        ("MagicCarpetVehicle", Family::Flying),
        ("CannonTurret", Family::Cannon),
        ("RowBoatArmor", Family::Rowboat),
        ("TankVehicle", Family::Wheeled),
        ("TankTurretPlayer", Family::Turret),
        ("skiVehicle", Family::Skis),
        ("deathVehicle", Family::Tumble),
    ];
    let mut definitions = vec![];
    let vanilla_id = |kind: &str, name: &str| format!("v20.{kind}.{}", name.to_lowercase());
    for (name, family) in entries {
        definitions.push(lower(name, family, &blocks, &models, &files, &vanilla_id)?);
    }
    let mut animation_aliases = BTreeMap::new();
    if let Some(horse) = blocks.get("horsedts") {
        for (key, value) in &horse.fields {
            if key.starts_with("sequence") {
                let words: Vec<_> = value.split_whitespace().collect();
                if words.len() == 2 {
                    let vp = virtual_path(&horse.package, words[0]);
                    let asset = assets
                        .iter()
                        .find(|a| a.virtual_path.eq_ignore_ascii_case(&vp))
                        .with_context(|| format!("missing horse animation {vp}"))?;
                    animation_aliases.insert(
                        format!("v20.vehicle.horsearmor::{}", words[1]),
                        asset.path.clone(),
                    );
                }
            }
        }
    }
    let pack=Pack{schema_version:SCHEMA_VERSION,animation_aliases,definitions,assets,evidence:blocks.values().map(|b|b.evidence.clone()).collect(),unresolved:vec!["Exact original physics solver parity requires Maxwell playtest; native Rapier adaptation preserves authored inputs, not engine numerical equivalence".into(),"Native material asset index preserves all package textures; renderer must resolve material names against virtual paths, colorShift sentinels and default base textures".into(),"Horse external DSQ clips are included; host animation adapter must bind authored sequence aliases".into()]};
    pack.validate()?;
    // Preflight every output before creating any directory, and coalesce
    // repeated content-addressed textures only when the bytes agree.
    let mut unique = BTreeMap::<String, (String, Vec<u8>)>::new();
    for (path, bytes) in pending {
        bri_package::path::inside(&out, &path).map_err(anyhow::Error::msg)?;
        let key = path.to_ascii_lowercase();
        if let Some((existing, data)) = unique.get(&key) {
            ensure!(
                existing == &path && data == &bytes,
                "conflicting output asset {path}"
            );
        } else {
            unique.insert(key, (path, bytes));
        }
    }
    // Atomic create of the fresh root defeats pre-existing output aliases;
    // the data files are also created without overwrite.
    fs::create_dir(&out)?;
    for (_, (path, bytes)) in unique {
        let dst = bri_package::path::inside(&out, &path).map_err(anyhow::Error::msg)?;
        bri_files::create_new(&dst, &bytes)?;
    }
    pack.verify_assets(&out)?;
    bri_files::create_new(
        &out.join("vehicles.json"),
        &serde_json::to_vec_pretty(&pack)?,
    )?;
    println!(
        "Converted {} definitions, {} assets, {} source datablocks",
        pack.definitions.len(),
        pack.assets.len(),
        pack.evidence.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_paths_are_checked_before_io() {
        let root = Path::new("maps");
        assert!(mapped_asset(root, "nested/model.glb").is_ok());
        for path in [
            "../outside.glb",
            "models/../../outside.glb",
            "C:/outside.glb",
            "file:stream.glb",
            "/absolute.glb",
            "models/NUL.glb",
            "nested\\outside.glb",
        ] {
            assert!(mapped_asset(root, path).is_err(), "{path}");
        }
    }
}
