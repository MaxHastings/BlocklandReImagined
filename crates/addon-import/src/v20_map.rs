//! `bri-import-addon map`: an old Blockland map Add-On (`Map_*.zip` or its
//! folder: a `.mis` mission with its `.dif` interiors, `.ter` terrain,
//! textures and sky) as a map Add-On, through the same converter that
//! writes v20's own maps (docs/architecture/map-packages.md, step 5).
//!
//! The converter reads a v20 install, so the Add-On is laid out as one in a
//! scratch folder: `Add-Ons/<Map_Name>` beside the install's `base/` (hard
//! links, or copies across drives) when `--v20` names one, for the
//! textures, skies and models a map borrows from the base game.
use anyhow::{Context, Result, ensure};
use bri_content::text::decode_utf8_or_windows_1252;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Options {
    /// `Map_Name.zip`, or its folder.
    pub input: PathBuf,
    pub out: PathBuf,
    /// A v20 install (holding `base/`) for what the map borrows from it.
    pub v20: Option<PathBuf>,
    /// The mission to take when the Add-On holds more than one.
    pub mission: Option<String>,
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: String,
}

/// What the import made.
pub struct Imported {
    /// One map per mission, in the missions' order.
    pub map_ids: Vec<String>,
    pub missions: Vec<String>,
    pub files: usize,
    /// Exact instances covered by emitted audio assets and host rules.
    pub audio_nodes: std::collections::BTreeMap<String, std::collections::BTreeSet<usize>>,
    pub audio_diagnostics: Vec<String>,
    pub audio_rules: Option<crate::ports::RulesPackage>,
}

/// A scratch folder removed only when this run created it.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "bri-map-import-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_exclusive(from: &Path, to: &Path, limit: u64) -> Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    ensure!(
        !bri_files::is_link(&meta) && meta.is_file() && meta.len() <= limit,
        "unsafe or oversized source file {}",
        from.display()
    );
    let input = std::fs::File::open(from)?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    bri_files::copy_bounded(input, &mut output, limit)
        .with_context(|| format!("copying {}", from.display()))?;
    Ok(())
}

/// Hard links avoid copying the reference install on the same drive, but a
/// failed link may mean the destination already exists. Never truncate it:
/// it may be another original file's hard link.
fn stage_file(from: &Path, to: &Path, limit: u64, link: bool) -> Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    ensure!(
        !bri_files::is_link(&meta) && meta.is_file() && meta.len() <= limit,
        "unsafe or oversized source file {}",
        from.display()
    );
    if link && std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    copy_exclusive(from, to, limit).with_context(|| format!("staging {}", from.display()))
}

/// A fresh directory tree with one spelling of every case-insensitive path.
fn mirror(from: &Path, to: &Path) -> Result<()> {
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    let mut count = 0usize;
    let mut total = 0u64;
    while let Some((from, to)) = stack.pop() {
        let meta = std::fs::symlink_metadata(&from)?;
        ensure!(
            meta.is_dir() && !bri_files::is_link(&meta),
            "linked or invalid source folder {}",
            from.display()
        );
        std::fs::create_dir(&to)?;
        let mut seen = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(&from)? {
            let entry = entry?;
            count += 1;
            ensure!(
                count <= crate::source::MAX_MEMBERS,
                "staged folder member budget"
            );
            let filename = entry.file_name();
            let name = filename.to_str().context("invalid source filename")?;
            ensure!(
                bri_package::path::problem(name).is_none(),
                "unsafe source filename {name}"
            );
            ensure!(
                seen.insert(name.to_ascii_lowercase()),
                "case-aliased source filename {name}"
            );
            let (path, target) = (entry.path(), to.join(name));
            let meta = std::fs::symlink_metadata(&path)?;
            ensure!(
                !bri_files::is_link(&meta),
                "linked source member {}",
                path.display()
            );
            if meta.is_dir() {
                stack.push((path, target));
            } else if meta.is_file() {
                total = total
                    .checked_add(meta.len())
                    .context("staged folder byte overflow")?;
                ensure!(
                    total <= crate::source::MAX_TOTAL_BYTES as u64,
                    "staged folder byte budget"
                );
                stage_file(&path, &target, crate::source::MAX_MEMBER_BYTES, true)?;
            }
        }
    }
    Ok(())
}

/// Read only selected members of one original Add-On, with one literal
/// normalized name, and enforce its existing member and aggregate budgets.
fn selected_members(
    input: &Path,
    extensions: &[&str],
    limit: u64,
) -> Result<Vec<(String, Vec<u8>)>> {
    let selected = |name: &str| {
        Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|extension| extensions.iter().any(|e| e.eq_ignore_ascii_case(extension)))
    };
    let mut members = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0usize;
    let mut push = |name: String, data: Vec<u8>| -> Result<()> {
        ensure!(
            bri_package::path::problem(&name).is_none(),
            "unsafe source member {name}"
        );
        ensure!(
            seen.insert(name.to_ascii_lowercase()),
            "case-aliased source member {name}"
        );
        total = total
            .checked_add(data.len())
            .context("source byte overflow")?;
        ensure!(
            total <= crate::source::MAX_TOTAL_BYTES,
            "selected source byte budget"
        );
        members.push((name, data));
        Ok(())
    };
    let meta = std::fs::symlink_metadata(input)?;
    ensure!(
        !bri_files::is_link(&meta),
        "linked input {}",
        input.display()
    );
    if meta.is_dir() {
        let mut stack = vec![input.to_path_buf()];
        let mut count = 0usize;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir)? {
                let path = entry?.path();
                count += 1;
                ensure!(count <= crate::source::MAX_MEMBERS, "source member budget");
                let meta = std::fs::symlink_metadata(&path)?;
                ensure!(
                    !bri_files::is_link(&meta),
                    "linked source member {}",
                    path.display()
                );
                if meta.is_dir() {
                    stack.push(path);
                } else if meta.is_file() {
                    let name = path
                        .strip_prefix(input)?
                        .to_str()
                        .context("invalid source member")?
                        .replace('\\', "/");
                    if selected(&name) {
                        push(name, bri_files::read_file_bounded(&path, limit)?)?;
                    }
                }
            }
        }
    } else {
        ensure!(
            meta.is_file() && meta.len() <= crate::source::MAX_TOTAL_BYTES as u64 + (16 << 20),
            "source archive byte budget"
        );
        let mut zip = zip::ZipArchive::new(std::fs::File::open(input)?)?;
        ensure!(
            zip.len() <= crate::source::MAX_MEMBERS,
            "source archive member budget"
        );
        for i in 0..zip.len() {
            let member = zip.by_index(i)?;
            let name = member.name().replace('\\', "/");
            if member.is_file() && selected(&name) {
                ensure!(member.size() <= limit, "oversized source member {name}");
                push(name, bri_files::read_bounded(member, limit)?)?;
            }
        }
    }
    members.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(members)
}

/// Other Add-Ons named by the map's missions and terrains (a terrain's
/// layers can be another map's textures).
fn borrowed(input: &Path, stem: &str) -> Result<Vec<String>> {
    let missions = selected_members(input, &["mis", "ter"], 16 << 20)?;
    let mut names = std::collections::BTreeMap::new();
    for (_, text) in missions {
        let text = decode_utf8_or_windows_1252(&text).replace('\\', "/");
        let lower = text.to_ascii_lowercase();
        // `add-ons/Name/...` and the mission's mod-root form `~/Name/...`.
        let starts = lower
            .match_indices("add-ons/")
            .map(|(at, m)| at + m.len())
            .chain(
                lower
                    .match_indices("~/")
                    .filter(|(at, _)| !lower[*at..].starts_with("~/data/"))
                    .map(|(at, m)| at + m.len()),
            );
        for start in starts {
            let name: String = text[start..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            // A folder name, so followed by a slash.
            let folder = text[start + name.len()..].starts_with('/');
            if folder && !name.is_empty() && !name.eq_ignore_ascii_case(stem) {
                names.entry(name.to_ascii_lowercase()).or_insert(name);
            }
        }
    }
    Ok(names.into_values().collect())
}

/// Torque resolves borrowed Add-On names case-insensitively. Select the
/// actual unique source entry, preferring a zip over a folder in that place.
fn find_borrowed(place: &Path, other: &str) -> Result<Option<(PathBuf, bool)>> {
    let meta = match std::fs::symlink_metadata(place) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_dir() && !bri_files::is_link(&meta),
        "linked source folder {}",
        place.display()
    );
    let zip_name = format!("{other}.zip");
    let (mut archive, mut folder) = (None, None);
    for entry in std::fs::read_dir(place)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let (slot, wants_file) = if name.eq_ignore_ascii_case(&zip_name) {
            (&mut archive, true)
        } else if name.eq_ignore_ascii_case(other) {
            (&mut folder, false)
        } else {
            continue;
        };
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        ensure!(
            !bri_files::is_link(&meta),
            "linked borrowed source {}",
            path.display()
        );
        ensure!(
            if wants_file {
                meta.is_file()
            } else {
                meta.is_dir()
            },
            "invalid borrowed source {}",
            path.display()
        );
        ensure!(
            slot.replace((path, wants_file)).is_none(),
            "ambiguous borrowed source {name}"
        );
    }
    Ok(archive.or(folder))
}

fn local_map_ids(chosen: &[String], addon_id: &str) -> Result<Vec<String>> {
    if chosen.len() == 1 {
        return Ok(vec![addon_id.to_owned()]);
    }
    let mut seen = std::collections::BTreeSet::new();
    chosen
        .iter()
        .map(|mission| {
            let filename = mission.rsplit('/').next().unwrap_or(mission);
            let stem = filename.rsplit_once('.').map_or(filename, |(stem, _)| stem);
            let id = crate::namespace_for(stem)?;
            ensure!(
                seen.insert(id.clone()),
                "missions collide at native map id {id}"
            );
            Ok(id)
        })
        .collect()
}

pub fn import(opts: &Options) -> Result<Imported> {
    import_with_installed(opts, None)
}

pub(crate) fn import_with_installed(opts: &Options, installed: Option<&Path>) -> Result<Imported> {
    let sources = std::iter::once(opts.input.as_path())
        .chain(opts.v20.as_deref())
        .collect::<Vec<_>>();
    let opts = Options {
        out: bri_package::path::fresh_destination(&opts.out, &sources)
            .map_err(anyhow::Error::msg)?,
        ..opts.clone()
    };
    let opts = &opts;
    let input = opts
        .input
        .canonicalize()
        .with_context(|| format!("{} is missing", opts.input.display()))?;
    let stem = (if input.is_dir() {
        input.file_name()
    } else {
        input.file_stem()
    })
    .and_then(|name| name.to_str())
    .context("the map Add-On has no valid name")?
    .to_owned();
    ensure!(
        bri_package::path::problem(&stem).is_none(),
        "unsafe map Add-On name"
    );
    let scratch = Scratch::new()?;
    let root = scratch.0.join("v20");
    std::fs::create_dir(&root)?;
    let addons = root.join("Add-Ons");
    std::fs::create_dir(&addons)?;
    let archive_limit = crate::source::MAX_TOTAL_BYTES as u64 + (16 << 20);
    if input.is_dir() {
        mirror(&input, &addons.join(&stem))?;
    } else {
        stage_file(
            &input,
            &addons.join(format!("{stem}.zip")),
            archive_limit,
            false,
        )?;
    }
    if let Some(v20) = &opts.v20 {
        let v20 = v20.canonicalize()?;
        let base = v20.join("base");
        ensure!(
            base.is_dir(),
            "{} has no base folder; --v20 names a Blockland v20 install",
            v20.display()
        );
        mirror(&base, &root.join("base"))?;
        let beside = input.parent().map(Path::to_path_buf);
        let places: Vec<PathBuf> = [Some(v20.join("Add-Ons")), beside]
            .into_iter()
            .flatten()
            .collect();
        for other in borrowed(&input, &stem)? {
            let mut found = None;
            for place in &places {
                if let Some(value) = find_borrowed(place, &other)? {
                    found = Some(value);
                    break;
                }
            }
            match found {
                Some((source, is_archive)) => {
                    let name = source.file_name().context("borrowed source filename")?;
                    let target = addons.join(name);
                    if is_archive {
                        stage_file(&source, &target, archive_limit, false)?;
                    } else {
                        mirror(&source, &target)?;
                    }
                }
                None => eprintln!(
                    "warning: the map uses files from {other}, which is not in {}",
                    places
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" or ")
                ),
            }
        }
    } else {
        std::fs::create_dir(root.join("base"))?;
    }

    let converted = scratch.0.join("converted");
    let conversion =
        bri_convert::convert_root::run(vec![root.clone().into(), converted.clone().into()]);
    let manifest: Value = serde_json::from_slice(
        &bri_files::read_file_bounded(&converted.join("manifest.json"), 64 << 20)
            .with_context(|| format!("converting the map's files: {conversion:?}"))?,
    )?;
    // The reference also contains unrelated legacy bricks and editor shapes.
    // Failed base assets remain diagnostics; map_bundle requires a converted
    // output for every asset the chosen mission actually references.
    if let Err(error) = conversion {
        let mut fatal = Vec::new();
        for record in manifest["records"].as_array().into_iter().flatten() {
            if record["error"].is_null() {
                continue;
            }
            let diagnostic = format!("{}: {}", record["virtual_path"], record["error"]);
            if record["virtual_path"]
                .as_str()
                .is_some_and(|path| path.starts_with("base/"))
            {
                eprintln!("warning: reference asset did not convert: {diagnostic}");
            } else {
                fatal.push(diagnostic);
            }
        }
        fatal.extend(
            manifest["scan_errors"]
                .as_array()
                .into_iter()
                .flatten()
                .map(ToString::to_string),
        );
        ensure!(
            fatal.is_empty(),
            "converting the map's files: {error:#}: {}",
            fatal.join("; ")
        );
    }
    let prefix = format!("add-ons/{}/", stem.to_ascii_lowercase());
    let missions: Vec<String> = manifest["records"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["virtual_path"].as_str())
        .filter(|p| {
            p.to_ascii_lowercase().starts_with(&prefix) && p.to_ascii_lowercase().ends_with(".mis")
        })
        .map(str::to_owned)
        .collect();
    let mut chosen: Vec<String> = match &opts.mission {
        Some(wanted) => vec![
            missions
                .iter()
                .find(|m| {
                    let m = m.to_ascii_lowercase();
                    m.ends_with(&format!("/{}", wanted.to_ascii_lowercase()))
                        || m.ends_with(&format!("/{}.mis", wanted.to_ascii_lowercase()))
                })
                .cloned()
                .with_context(|| {
                    format!("no mission {wanted} in it; it has {}", missions.join(", "))
                })?,
        ],
        // Every mission becomes a map of the one Add-On (a day and a night
        // version of the same place).
        None => missions.clone(),
    };
    ensure!(
        !chosen.is_empty(),
        "{} holds no .mis mission",
        input.display()
    );
    // map_bundle lists its maps in mission order.
    chosen.sort();

    // The maps under the Add-On's own name: one map takes the Add-On's id,
    // several take their missions' names. Each map is its own bundle (a
    // map's bundle.json lists just that map), in map/ for one and
    // map/<id>/ for several.
    let addon_id = opts.id.clone().unwrap_or_else(|| {
        let lower = stem.to_ascii_lowercase();
        lower.strip_prefix("map_").unwrap_or(&lower).to_string()
    });
    let ns = crate::namespace_for(&addon_id)?;
    let local_ids = local_map_ids(&chosen, &addon_id)?;
    let output_parent = opts.out.parent().context("map output has no parent")?;
    std::fs::create_dir_all(output_parent)?;
    std::fs::create_dir(&opts.out)?;
    let mut maps = Vec::new();
    let mut audio_scenes = Vec::new();
    let mut files = 0;
    for (k, mission) in chosen.iter().enumerate() {
        let bundle_dir = scratch.0.join(format!("bundle{k}"));
        let mut args = vec![
            root.to_string_lossy().into_owned(),
            converted.to_string_lossy().into_owned(),
            bundle_dir.to_string_lossy().into_owned(),
            "--stand-in-missing-terrain-textures".into(),
            mission.clone(),
        ];
        if let Some(content) = installed {
            let set = bri_package::packages::PackageSet::load_root(content)?;
            if set
                .packages
                .iter()
                .any(|p| p.role.as_deref() == Some("map_bundle"))
            {
                let bundle = set.role_dir(content, "map_bundle")?;
                args.extend(["--sky-bundle".into(), bundle.to_string_lossy().into_owned()]);
            }
        }
        bri_convert::map_bundle::run(args)
        .with_context(|| {
            format!(
                "packaging {mission}{}",
                if opts.v20.is_none() {
                    " (if it names base textures or models, add --v20 with your Blockland v20 folder)"
                } else {
                    ""
                }
            )
        })?;
        let mut bundle: Value = serde_json::from_slice(&bri_files::read_file_bounded(
            &bundle_dir.join("bundle.json"),
            64 << 20,
        )?)?;
        let entry = bundle["maps"][0].clone();
        let old = entry["id"]
            .as_str()
            .context("the bundle names no map")?
            .to_string();
        let scene_file = entry["file"]
            .as_str()
            .context("the bundle names no scene")?
            .to_string();
        let id = local_ids[k].clone();
        let map_id = format!("{ns}:map/{id}");
        let scene_source =
            bri_package::path::inside(&bundle_dir, &scene_file).map_err(anyhow::Error::msg)?;
        let mut scene: Value =
            serde_json::from_slice(&bri_files::read_file_bounded(&scene_source, 64 << 20)?)?;
        let name = match (&opts.name, chosen.len()) {
            (Some(name), 1) => name.clone(),
            _ => entry["name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| id.clone()),
        };
        scene["id"] = json!(map_id);
        scene["name"] = json!(name);
        bundle["maps"] = json!([{ "id": map_id, "name": name, "file": scene_file }]);
        if let Value::Object(top) = &mut bundle {
            for (_, value) in top.iter_mut() {
                if let Value::Object(by_map) = value
                    && let Some(record) = by_map.remove(&old)
                {
                    by_map.insert(map_id.clone(), record);
                }
            }
        }
        let folder = if chosen.len() == 1 {
            "map".to_string()
        } else {
            format!("map/{id}")
        };
        let dir = bri_package::path::inside(&opts.out, &folder).map_err(anyhow::Error::msg)?;
        std::fs::create_dir_all(dir.parent().context("map directory parent")?)?;
        std::fs::create_dir(&dir)?;
        for entry in std::fs::read_dir(&bundle_dir)? {
            let entry = entry?;
            let file = entry.file_name();
            if file == "bundle.json" || file == *scene_file.as_str() {
                continue;
            }
            let name = file.to_str().context("invalid generated bundle member")?;
            let destination = bri_package::path::inside(&dir, name).map_err(anyhow::Error::msg)?;
            copy_exclusive(&entry.path(), &destination, u64::MAX)?;
            files += 1;
        }
        files += foliage(&root, mission, &map_id, &scene, &dir)?;
        files += emitters(&root, &stem, &ns, &scene, &dir)?;
        if let Some(image) = preview(&root, mission, &dir) {
            bundle["maps"][0]["preview"] = serde_json::to_value(image)?;
            files += 1;
        }
        let scene_destination =
            bri_package::path::inside(&dir, &scene_file).map_err(anyhow::Error::msg)?;
        bri_files::create_new(&scene_destination, &serde_json::to_vec_pretty(&scene)?)?;
        bri_files::create_new(
            &dir.join("bundle.json"),
            &serde_json::to_vec_pretty(&bundle)?,
        )?;
        files += 2;
        audio_scenes.push((map_id.clone(), mission.clone(), scene));
        maps.push((map_id, name, format!("{folder}/bundle.json")));
    }

    let name = match (&opts.name, maps.as_slice()) {
        (Some(name), _) => name.clone(),
        (None, [(_, name, _)]) => name.clone(),
        (None, _) => stem.clone(),
    };
    let mut provides: Vec<Value> = maps
        .iter()
        .map(|(id, _, file)| json!({ "kind": "map", "id": id, "file": file }))
        .collect();
    let audio = crate::map_audio::export(
        &input,
        &opts.out,
        &ns,
        &opts.version,
        &audio_scenes,
        &mut provides,
        Some(&sources),
    )?;
    files += audio.files;
    let manifest = json!({
        "schema_version": 1,
        "id": ns,
        "version": opts.version,
        "api": 1,
        "name": name,
        "description": format!("{name}, a Blockland map ({stem}) imported by bri-import-addon map."),
        "authors": [],
        "license": "proprietary",
        "provenance": { "source": format!("Blockland map Add-On {stem}, missions {}", chosen.join(", ")), "notes": "Imported by bri-import-addon map. Set the licence of the original map." },
        "dependencies": {},
        "companions": audio.rules.iter().map(|r|r.id.clone()).collect::<Vec<_>>(),
        "provides": provides,
    });
    bri_files::create_new(
        &opts.out.join("package.json"),
        &serde_json::to_vec_pretty(&manifest)?,
    )?;
    if !audio.covered.is_empty() {
        let check = bri_package_runtime::check::check(
            &opts.out.parent().context("map output has no parent")?.join(
                &audio
                    .rules
                    .as_ref()
                    .context("audio has no rules consumer")?
                    .dir,
            ),
        );
        ensure!(
            check.ok,
            "Native map-audio assets/consumer failed validation: {check}"
        );
    }
    Ok(Imported {
        map_ids: maps.into_iter().map(|(id, _, _)| id).collect(),
        missions: chosen,
        files: files + 1,
        audio_nodes: audio.covered,
        audio_diagnostics: audio.diagnostics,
        audio_rules: audio.rules,
    })
}

/// v20 getMissionPreviewImage: first existing companion PNG, then JPG.
/// Preview failure is cosmetic; never synthesize art or fail the map for it.
fn preview(root: &Path, mission: &str, output: &Path) -> Option<bri_content::environment::Image> {
    let stem = mission.rsplit_once('.')?.0;
    for extension in ["png", "jpg"] {
        let source = format!("{stem}.{extension}");
        let result = (|| -> Result<Option<bri_content::environment::Image>> {
            let Some(bytes) = bri_convert::environment::read_original(root, &source)? else {
                return Ok(None);
            };
            ensure!(bytes.len() <= 4 * 1024 * 1024, "Map preview exceeds 4 MiB");
            let reader =
                image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
            let expected = if extension == "png" {
                image::ImageFormat::Png
            } else {
                image::ImageFormat::Jpeg
            };
            ensure!(
                reader.format() == Some(expected),
                "Map preview format disagrees with companion extension"
            );
            let (width, height) = reader.into_dimensions()?;
            ensure!(
                width > 0
                    && height > 0
                    && width <= 8192
                    && height <= 8192
                    && u64::from(width) * u64::from(height) <= 16_777_216,
                "Invalid map preview dimensions"
            );
            let mut reader =
                image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            reader.decode()?;
            let sha256 = format!("{:x}", Sha256::digest(&bytes));
            let file = format!("{sha256}.preview.{extension}");
            bri_files::create_new(&output.join(&file), &bytes)?;
            Ok(Some(bri_content::environment::Image {
                file,
                source: source.clone(),
                package: None,
                sha256,
                width,
                height,
            }))
        })();
        match result {
            Ok(None) => continue,
            Ok(image) => return image,
            Err(error) => {
                eprintln!("warning: map preview {source}: {error:#}; using the menu placeholder");
                return None;
            }
        }
    }
    None
}

fn node_transform(value: &Value) -> Result<[f32; 16]> {
    let transform: [f32; 16] = serde_json::from_value(value.clone())
        .context("node transform requires exactly 16 numbers")?;
    ensure!(
        transform.iter().all(|value| value.is_finite()),
        "nonfinite node transform"
    );
    Ok(transform)
}

/// The map's grass and foliage replicators as a foliage pack beside its
/// bundle (`foliage.json` and its images), which the game places on the
/// map as it loads. Returns how many files it wrote.
fn foliage(root: &Path, mission: &str, map_id: &str, scene: &Value, dir: &Path) -> Result<usize> {
    use bri_foliage::{Definition, Evidence, FoliagePack, Texture};
    use sha2::{Digest, Sha256};
    let text = bri_convert::environment::read_original(root, mission)?.unwrap_or_default();
    let mut pack = FoliagePack {
        schema_version: 1,
        definitions: vec![],
        textures: vec![],
        source_bundle: "bundle.json".into(),
    };
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (index, node) in scene["nodes"].as_array().into_iter().flatten().enumerate() {
        if node["kind"] != "foliage" {
            continue;
        }
        let properties: std::collections::BTreeMap<String, String> =
            serde_json::from_value(node["properties"].clone())?;
        let (_, grass) = bri_foliage::replicator_image(&properties)?;
        let reference = &properties[if grass { "grassfile" } else { "foliagefile" }];
        let image = bri_convert::water::resource(root, mission, reference, dir)
            .with_context(|| format!("the image {reference} of a grass or foliage replicator"))?;
        let texture = match pack.textures.iter().position(|t| t.sha256 == image.sha256) {
            Some(texture) => texture,
            None => {
                pack.textures.push(Texture {
                    id: format!("{map_id}/foliage/texture/{}", pack.textures.len()),
                    path: image.file.clone(),
                    sha256: image.sha256.clone(),
                    source: image.source.clone(),
                });
                pack.textures.len() - 1
            }
        };
        // The replicator's declaration in the mission, for its evidence.
        let class = if grass {
            "new fxgrassreplicator("
        } else {
            "new fxfoliagereplicator("
        };
        let nth = seen.entry(class.into()).or_default();
        let line = decode_utf8_or_windows_1252(&text)
            .lines()
            .enumerate()
            .filter(|(_, l)| l.to_ascii_lowercase().contains(class))
            .nth(*nth)
            .map_or(0, |(k, _)| k + 1);
        *nth += 1;
        let transform = node_transform(&node["transform"])?;
        pack.definitions.push(Definition::from_replicator(
            map_id,
            index,
            [12, 13, 14].map(|k| transform[k]),
            &properties,
            texture,
            Evidence {
                source: mission.to_string(),
                sha256: format!("{:x}", Sha256::digest(&text)),
                line,
                fields: properties.clone(),
                adaptations: vec![],
            },
        )?);
    }
    if pack.definitions.is_empty() {
        return Ok(0);
    }
    pack.validate()?;
    pack.images(dir)?;
    bri_files::create_new(
        &dir.join("foliage.json"),
        &serde_json::to_vec_pretty(&pack)?,
    )?;
    Ok(1)
}

/// The map's particle emitters (`ParticleEmitterNode`s: waterfalls, mist)
/// as `map_effects.json` beside its bundle, from the particle and emitter
/// datablocks its own scripts declare. Returns how many files it wrote.
fn emitters(root: &Path, stem: &str, ns: &str, scene: &Value, dir: &Path) -> Result<usize> {
    use bri_content::effects::{MapEffects, MapEmitter};
    use bri_convert::{effect_script::Declarations, effects};
    let placed: Vec<(usize, &Value)> = scene["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, n)| n["properties"]["source_class"] == "particleemitternode")
        .collect();
    if placed.is_empty() {
        return Ok(0);
    }
    // The Add-On's own scripts, read for their datablocks only.
    let mut declarations = Declarations::default();
    for (origin, text) in scripts(root, stem)? {
        if let Err(e) = declarations.read(&text, &origin) {
            eprintln!("warning: {origin}: {e:#}; its effects are left out");
        }
    }
    let find = |class: &str, name: &str| {
        declarations
            .entries
            .iter()
            .rev()
            .find(|d| d.class.eq_ignore_ascii_case(class) && d.name.eq_ignore_ascii_case(name))
    };
    let rename = |id: &str| {
        let (kind, name) = id
            .strip_prefix("v20/")
            .and_then(|r| r.split_once('/'))
            .unwrap_or(("effect", id));
        format!("{ns}:{kind}/{name}")
    };
    let mut out = MapEffects {
        schema_version: 1,
        particles: vec![],
        emitters: vec![],
        sources: vec![],
    };
    for (index, node) in placed {
        let name = node["properties"]["emitter"].as_str().unwrap_or_default();
        let emitter_id = format!("{ns}:emitter/{}", name.to_ascii_lowercase());
        if !out.emitters.iter().any(|e| e.id == emitter_id) {
            let Some(d) = find("ParticleEmitterData", name) else {
                eprintln!(
                    "warning: the map places emitter {name}, which its scripts do not declare; it is left out"
                );
                continue;
            };
            let converted = effects::emitter(d, &Default::default()).and_then(|(mut e, _)| {
                let mut particles = vec![];
                for id in &e.particles {
                    let particle = id.rsplit('/').next().unwrap_or(id);
                    let pd = find("ParticleData", particle).with_context(|| {
                        format!("its particle {particle} is not declared by the map")
                    })?;
                    let (mut p, _) = effects::particle(pd)?;
                    p.id = rename(&p.id);
                    particles.push(p);
                }
                e.id = emitter_id.clone();
                e.particles = e.particles.iter().map(|p| rename(p)).collect();
                Ok((e, particles))
            });
            match converted {
                Ok((e, particles)) => {
                    for p in particles {
                        if !out.particles.iter().any(|q| q.id == p.id) {
                            out.particles.push(p);
                        }
                    }
                    out.emitters.push(e);
                }
                Err(e) => {
                    eprintln!("warning: emitter {name}: {e:#}; it is left out");
                    continue;
                }
            }
        }
        let transform = node_transform(&node["transform"])?;
        let matrix = glam::Mat4::from_cols_array(&transform);
        let (_, rotation, position) = matrix.to_scale_rotation_translation();
        out.sources.push(MapEmitter {
            node: index,
            emitter: emitter_id,
            position: position.to_array(),
            rotation: rotation.normalize().to_array(),
            velocity: node["properties"]["velocity"]
                .as_str()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(1.0),
        });
    }
    if out.sources.is_empty() {
        return Ok(0);
    }
    out.validate()?;
    bri_files::create_new(
        &dir.join("map_effects.json"),
        &serde_json::to_vec_pretty(&out)?,
    )?;
    Ok(1)
}

/// The Add-On's `.cs` scripts (folder or zip, as it was staged), sorted by
/// path, as (`Add-Ons/<stem>/path`, text).
fn scripts(root: &Path, stem: &str) -> Result<Vec<(String, String)>> {
    let folder = root.join("Add-Ons").join(stem);
    let zip = root.join("Add-Ons").join(format!("{stem}.zip"));
    let input = if folder.is_dir() { folder } else { zip };
    let members = selected_members(&input, &["cs"], 4 << 20)?;
    Ok(members
        .into_iter()
        .map(|(name, bytes)| {
            (
                format!("Add-Ons/{stem}/{name}"),
                decode_utf8_or_windows_1252(&bytes).into_owned(),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A v3 `.ter`: a slope rising along x, one grass layer.
    fn ter() -> Vec<u8> {
        let mut out = vec![3u8];
        for _y in 0..256 {
            for x in 0..256u16 {
                out.extend((x * 16).to_le_bytes());
            }
        }
        out.extend(vec![0u8; 65536]);
        let name = b"Add-Ons/Map_Hills/grass";
        out.push(name.len() as u8);
        out.extend(name);
        // The other seven layer names are empty.
        out.extend([0u8; 7]);
        out.extend(vec![255u8; 65536]);
        out.extend(0u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out
    }

    const MISSION: &str = "//--- OBJECT WRITE BEGIN ---\r\n\
new SimGroup(MissionGroup) {\r\n\
   new ScriptObject(MissionInfo) { name = \"Rolling Hills\"; };\r\n\
   new Sun() { azimuth = \"238\"; elevation = \"33\"; color = \"0.6 0.6 0.6 1\"; ambient = \"0.4 0.4 0.4 1\"; };\r\n\
   new TerrainBlock(Terrain) { terrainFile = \"Add-Ons/Map_Hills/hills.ter\"; squareSize = \"8\"; };\r\n\
   new SpawnSphere() { position = \"0 0 40\"; };\r\n\
   new ParticleEmitterNode(Fall) { position = \"0 0 45\"; rotation = \"1 0 0 0\"; scale = \"1 1 1\"; dataBlock = \"GenericEmitterNode\"; emitter = \"HillsFallEmitter\"; velocity = \"1\"; };\r\n\
   new fxGrassReplicator(Grass) { position = \"0 0 40\"; seed = \"1376312589\"; grassFile = \"./tuft\"; grassCount = \"50\"; grassRetries = \"100\"; outerRadiusX = \"60\"; outerRadiusY = \"60\"; minWidth = \"1\"; maxWidth = \"2\"; minHeight = \"1\"; maxHeight = \"2\"; };\r\n\
};\r\n\
//--- OBJECT WRITE END ---\r\n";

    fn read_map_effects(path: &Path) -> bri_content::effects::MapEffects {
        let effects: bri_content::effects::MapEffects =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        effects.validate().unwrap();
        effects
    }

    #[test]
    fn malformed_native_transform_does_not_panic_or_move_to_origin() {
        assert!(node_transform(&json!([1, 2, 3])).is_err());
        assert!(node_transform(&json!(vec![1e100; 16])).is_err());
        assert_eq!(node_transform(&json!(vec![0.0; 16])).unwrap(), [0.0; 16]);
    }

    #[test]
    fn staging_collision_never_overwrites_original_hard_link() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let staged = dir.path().join("stage");
        std::fs::write(&a, b"original A").unwrap();
        std::fs::write(&b, b"replacement B").unwrap();
        stage_file(&a, &staged, 32, true).unwrap();
        assert!(stage_file(&b, &staged, 32, true).is_err());
        assert_eq!(std::fs::read(&a).unwrap(), b"original A");
        assert_eq!(std::fs::read(&staged).unwrap(), b"original A");
    }

    #[test]
    fn borrowed_aliases_use_one_actual_source_and_nested_missions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("Map_Test");
        std::fs::create_dir_all(input.join("nested")).unwrap();
        std::fs::write(
            input.join("nested/test.mis"),
            b"Add-Ons/Map_Other/foo ~/map_other/bar",
        )
        .unwrap();
        assert_eq!(borrowed(&input, "Map_Test").unwrap(), ["Map_Other"]);
        let actual = dir.path().join("Map_OTHER.zip");
        std::fs::write(&actual, b"archive").unwrap();
        assert_eq!(
            find_borrowed(dir.path(), "map_other").unwrap(),
            Some((actual, true))
        );
        assert!(selected_members(&input, &["mis"], 4).is_err());
        assert!(local_map_ids(&["a/test.mis".into(), "b/Test.mis".into()], "map").is_err());
    }

    #[test]
    fn broken_map_assets_remain_fatal_and_name_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("Map_Broken");
        std::fs::create_dir(&input).unwrap();
        std::fs::write(input.join("broken.dts"), b"invalid map shape").unwrap();
        let error = import(&Options {
            input,
            out: dir.path().join("out"),
            v20: None,
            mission: None,
            id: None,
            name: None,
            version: "1.0.0".into(),
        })
        .err()
        .expect("broken source assets must fail");
        assert!(
            format!("{error:#}")
                .to_ascii_lowercase()
                .contains("add-ons/map_broken/broken.dts"),
            "{error:#}"
        );
    }

    #[test]
    fn an_old_blockland_map_add_on_becomes_a_map_add_on() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("Map_Hills.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        let mut grass = Vec::new();
        image::RgbImage::from_pixel(4, 4, image::Rgb([40, 150, 40]))
            .write_to(
                &mut std::io::Cursor::new(&mut grass),
                image::ImageFormat::Png,
            )
            .unwrap();
        for (name, bytes) in [
            ("hills.mis", MISSION.as_bytes().to_vec()),
            ("hills.ter", ter()),
            ("grass.png", grass.clone()),
            ("tuft.png", grass),
            ("hills_resources.cs", br#"datablock ParticleData(HillsFallParticle) { textureName = "base/data/particles/cloud"; lifetimeMS = 1000; };
datablock ParticleEmitterData(HillsFallEmitter) { ejectionPeriodMS = 10; periodVarianceMS = 2; particles = HillsFallParticle; };
"#.to_vec()),
            ("description.txt", b"Title: Rolling Hills".to_vec()),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        zip.finish().unwrap();
        // The plain Import (the Add-Ons screen's, and the release bundle's)
        // hands a map Add-On to this converter, with its report.
        let report = crate::import(&crate::Options {
            input: zip_path.clone(),
            out: dir.path().join("hills-plain"),
            reference: None,
            core: vec![],
            installed: None,
            version: "1.0.0".into(),
        })
        .unwrap();
        assert_eq!(report.package.id, "map_hills");
        assert_eq!(report.source.title, "Rolling Hills");
        assert_eq!(report.summary.verdict, "converted");
        let manifest: Value = serde_json::from_slice(
            &std::fs::read(dir.path().join("hills-plain/package.json")).unwrap(),
        )
        .unwrap();
        assert!(
            manifest["provenance"]["source"]
                .as_str()
                .unwrap()
                .contains(&report.source.sha256)
        );
        assert!(dir.path().join("hills-plain/import-report.json").is_file());
        assert!(dir.path().join("hills-plain/map/bundle.json").is_file());

        let reference = dir.path().join("reference");
        std::fs::create_dir_all(reference.join("base")).unwrap();
        std::fs::write(reference.join("base/unused.dts"), b"invalid editor shape").unwrap();
        let out = dir.path().join("hills");
        let made = import(&Options {
            input: zip_path,
            out: out.clone(),
            v20: Some(reference),
            mission: None,
            id: None,
            name: None,
            version: "1.0.0".into(),
        })
        .unwrap();
        assert_eq!(made.map_ids, ["hills:map/hills"]);
        let check = bri_package_runtime::check::check(&out);
        assert!(check.ok, "{check}");
        let native = bri_sim::map::NativeMap::load(&out.join("map"), &made.map_ids[0]).unwrap();
        assert_eq!(native.terrain.len(), 1);
        assert_eq!(native.scene.name, "Rolling Hills");
        // Its grass comes as a foliage pack beside the bundle.
        let pack = bri_foliage::FoliagePack::load(out.join("map/foliage.json")).unwrap();
        assert_eq!(pack.definitions.len(), 1);
        assert_eq!(pack.definitions[0].scene, made.map_ids[0]);
        assert_eq!(pack.definitions[0].count, 50);
        assert_eq!(pack.images(out.join("map")).unwrap().len(), 1);
        // Its waterfall emitter, from the datablocks its script declares.
        let effects = read_map_effects(&out.join("map/map_effects.json"));
        assert_eq!(effects.emitters[0].id, "hills:emitter/hillsfallemitter");
        assert_eq!(effects.particles[0].texture, "base/data/particles/cloud");
        assert_eq!(effects.sources.len(), 1);
        assert_eq!(effects.sources[0].position, [0.0, 45.0, 0.0]);
        for drawn in [
            bri_render::scene_loader::load_map_bundle(&out.join("map"), &made.map_ids[0]).unwrap(),
            bri_render::scene_loader::load_map_bundle_dynamic(&out.join("map"), &made.map_ids[0])
                .unwrap(),
        ] {
            assert_eq!(drawn.terrain.len(), 1);
        }
    }
}
