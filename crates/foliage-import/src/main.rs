use anyhow::{Context, Result, ensure};
use bri_foliage::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
const MAX_INPUT_BYTES: u64 = 16 * 1024 * 1024;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn native_origin(v: &Value) -> Result<[f32; 3]> {
    let matrix: [f32; 16] = serde_json::from_value(v.clone())
        .context("native transform requires exactly 16 numbers")?;
    ensure!(
        matrix.iter().all(|v| v.is_finite()),
        "nonfinite native transform"
    );
    Ok([matrix[12], matrix[13], matrix[14]])
}

// Resolve every case-insensitive source component uniquely, refusing aliases
// or links rather than relying on platform directory enumeration order.
fn source_image(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    if let Some(problem) = bri_package::path::problem(&rel) {
        anyhow::bail!("unsafe source resource: {problem}");
    }
    let mut at = root.to_path_buf();
    for part in rel.split('/') {
        let matches = std::fs::read_dir(&at)?.collect::<std::io::Result<Vec<_>>>()?;
        let mut matches = matches
            .into_iter()
            .filter(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part));
        let entry = matches
            .next()
            .context("missing original foliage image component")?;
        ensure!(
            matches.next().is_none(),
            "ambiguous foliage image component {part}"
        );
        at = entry.path();
        ensure!(
            !bri_files::is_link(&std::fs::symlink_metadata(&at)?),
            "linked foliage source"
        );
    }
    Ok(at)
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
    ensure!(!out.exists(), "output exists");
    Ok(out)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 4,
        "usage: bri-foliage-import SOURCE_ROOT NATIVE_MAP_BUNDLE NEW_OUTPUT"
    );
    let source = Path::new(&args[1]).canonicalize()?;
    let bundle = Path::new(&args[2]).canonicalize()?;
    let out = fresh_output(Path::new(&args[3]), &[&source, &bundle])?;
    let zip_path = bri_package::path::inside(&source, "Add-Ons/Map_Bedroom.zip")
        .map_err(anyhow::Error::msg)?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
    ensure!(zip.len() <= 65536, "archive entry budget exceeded");
    let mission_entry = zip.by_name("bedroom.mis")?;
    ensure!(
        mission_entry.size() <= MAX_INPUT_BYTES,
        "oversized mission source"
    );
    let mission = String::from_utf8(bri_files::read_bounded(mission_entry, MAX_INPUT_BYTES)?)?;
    let mut pack = FoliagePack {
        schema_version: 1,
        definitions: vec![],
        textures: vec![],
        // The bundle's directory name, not where this machine keeps it: the
        // pack is shared, so its bytes cannot depend on a local path.
        source_bundle: std::path::Path::new(&args[2])
            .file_name()
            .map_or_else(|| args[2].clone(), |n| n.to_string_lossy().into_owned()),
    };
    let mut images = vec![];
    let mut image_bytes = 0usize;
    let mut scenes: Vec<_> = std::fs::read_dir(&bundle)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(".scene.json"))
        .collect();
    scenes.sort();
    for scene_path in scenes {
        ensure!(
            !bri_files::is_link(&std::fs::symlink_metadata(&scene_path)?),
            "linked scene source"
        );
        let scene: Value =
            serde_json::from_slice(&bri_files::read_file_bounded(&scene_path, MAX_INPUT_BYTES)?)?;
        let scene_id = scene["id"].as_str().context("scene id")?;
        for (index, node) in scene["nodes"]
            .as_array()
            .context("nodes")?
            .iter()
            .enumerate()
        {
            if node["kind"] != "foliage" {
                continue;
            }
            ensure!(
                scene_id.ends_with("map_bedroom/bedroom.mis"),
                "new foliage map requires source provenance"
            );
            let f: BTreeMap<String, String> = serde_json::from_value(node["properties"].clone())?;
            let (rel, grass) = replicator_image(&f)?;
            let prefix = if grass { "grass" } else { "foliage" };
            let file = source_image(&source, &rel)?;
            let bytes = bri_files::read_file_bounded(&file, MAX_INPUT_BYTES)?;
            ensure!(pack.textures.len() < 128, "foliage texture count exceeded");
            image_bytes = image_bytes
                .checked_add(bytes.len())
                .context("foliage image size overflow")?;
            ensure!(
                image_bytes <= 128 * 1024 * 1024,
                "aggregate foliage image bytes exceeded"
            );
            let sha = hash(&bytes);
            let texture = pack.textures.len();
            pack.textures.push(Texture {
                id: format!("v20.foliage.texture.{prefix}"),
                path: format!("{sha}.png"),
                sha256: sha,
                source: rel.clone(),
            });
            images.push(bytes);
            let origin = native_origin(&node["transform"])?;
            let class = if grass {
                "fxGrassReplicator"
            } else {
                "fxFoliageReplicator"
            };
            let line = mission
                .lines()
                .position(|l| l.contains(&format!("new {class}(")))
                .context("source class declaration")?
                + 1;
            let definition = Definition::from_replicator(
                scene_id,
                index,
                origin,
                &f,
                texture,
                Evidence {
                    source: "Add-Ons/Map_Bedroom.zip::bedroom.mis".into(),
                    sha256: hash(mission.as_bytes()),
                    line,
                    fields: f.clone(),
                    adaptations: vec![],
                },
            )?;
            pack.definitions.push(definition);
        }
    }
    pack.validate()?;
    std::fs::create_dir(&out)?;
    let mut written = std::collections::BTreeSet::new();
    for (texture, bytes) in pack.textures.iter().zip(images) {
        if written.insert(texture.path.clone()) {
            bri_files::create_new(&out.join(&texture.path), &bytes)?;
        }
    }
    pack.images(&out)?;
    bri_files::create_new(
        &out.join("foliage.json"),
        &serde_json::to_vec_pretty(&pack)?,
    )?;
    println!(
        "{} replicators / {} requested plants / {} original textures",
        pack.definitions.len(),
        pack.definitions.iter().map(|d| d.count).sum::<u32>(),
        pack.textures.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transform_rejects_truncation_wrong_type_and_overflow() {
        let valid = serde_json::json!([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 4, 5, 6, 1]);
        assert_eq!(native_origin(&valid).unwrap(), [4., 5., 6.]);
        assert!(native_origin(&serde_json::json!([1, 2])).is_err());
        let mut invalid = valid.clone();
        invalid[12] = serde_json::json!("oops");
        assert!(native_origin(&invalid).is_err());
        invalid[12] = serde_json::json!(1e100);
        assert!(native_origin(&invalid).is_err());
    }
}
