//! Bounded literal AudioEmitter adaptation into ordinary native sound/rule data.
//! No source script execution, runtime Torque dependency, or map-name policy.
use anyhow::{Context, Result, bail, ensure};
use bri_content::scene::{Node, Scene};
use bri_content::text::decode_utf8_or_windows_1252;
use bri_convert::effect_script::Declarations;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// Refresh only audio on a private copy of a verified native map import.
/// The seed's source/geometry identity remains intact; this does not stamp a
/// new whole-import generation receipt or run terrain/lighting conversion.
pub fn refresh(input: &Path, out: &Path) -> Result<()> {
    let parent = out.parent().context("map output has no parent")?;
    let meta = std::fs::symlink_metadata(out)?;
    ensure!(
        meta.is_dir() && !bri_files::is_link(&meta),
        "map output must be a real directory"
    );
    let staging = tempfile::tempdir_in(parent)?;
    let staged_out = staging
        .path()
        .join(out.file_name().context("map output has no name")?);
    copy_tree(out, &staged_out)?;
    let rules = refresh_in_place(input, &staged_out)?;
    let mut commits = Vec::new();
    if let Some(rules) = rules {
        commits.push((staging.path().join(&rules.dir), parent.join(&rules.dir)));
    }
    commits.push((staged_out, out.to_path_buf()));
    commit_directories(&commits)
}

fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(source)?;
    ensure!(
        !bri_files::is_link(&meta),
        "refusing to stage through a link: {}",
        source.display()
    );
    if meta.is_dir() {
        std::fs::create_dir(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
    } else if meta.is_file() {
        std::fs::copy(source, destination)?;
    } else {
        bail!("unsupported map output entry: {}", source.display());
    }
    Ok(())
}

#[derive(Debug)]
struct CommitEntry {
    staged: PathBuf,
    destination: PathBuf,
    backup_root: Option<PathBuf>,
    backup: Option<PathBuf>,
    destination_existed: bool,
    backup_attempted: bool,
    original_moved: bool,
    installed: bool,
}

impl CommitEntry {
    fn new(pair: &(PathBuf, PathBuf)) -> Self {
        Self {
            staged: pair.0.clone(),
            destination: pair.1.clone(),
            backup_root: None,
            backup: None,
            destination_existed: false,
            backup_attempted: false,
            original_moved: false,
            installed: false,
        }
    }
}

fn transaction_metadata(path: &Path) -> Result<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error)
            .with_context(|| format!("inspecting map audio transaction path {}", path.display())),
    }
}

fn ensure_transaction_directory(path: &Path, meta: &std::fs::Metadata) -> Result<()> {
    ensure!(
        meta.is_dir() && !bri_files::is_link(meta),
        "map audio transaction path must be a real directory, not a link: {}",
        path.display()
    );
    Ok(())
}

fn normalized_transaction_path(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)
        .with_context(|| format!("resolving map audio transaction path {}", path.display()))?;
    if transaction_metadata(&absolute)?.is_some() {
        return std::fs::canonicalize(&absolute).with_context(|| {
            format!(
                "canonicalizing map audio transaction path {}",
                path.display()
            )
        });
    }
    let parent = absolute
        .parent()
        .context("map audio transaction path has no parent")?;
    let parent = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let name = absolute
        .file_name()
        .context("map audio transaction path has no name")?;
    Ok(parent.join(name))
}

fn validate_transaction_paths(pairs: &[(PathBuf, PathBuf)]) -> Result<()> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for (staged, destination) in pairs {
        let staged_meta = transaction_metadata(staged)?.with_context(|| {
            format!(
                "staged map audio directory is missing: {}",
                staged.display()
            )
        })?;
        ensure_transaction_directory(staged, &staged_meta)?;
        if let Some(meta) = transaction_metadata(destination)? {
            ensure_transaction_directory(destination, &meta)?;
        }
        for path in [
            normalized_transaction_path(staged)?,
            normalized_transaction_path(destination)?,
        ] {
            for other in &paths {
                ensure!(
                    !path.starts_with(other) && !other.starts_with(&path),
                    "map audio transaction paths overlap: {} and {}",
                    path.display(),
                    other.display()
                );
            }
            paths.push(path);
        }
    }
    Ok(())
}

fn move_installed_back(
    entry: &CommitEntry,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    let Some(meta) = transaction_metadata(&entry.destination)? else {
        bail!(
            "installed destination {} is missing; staged directory cannot be returned",
            entry.destination.display()
        );
    };
    ensure_transaction_directory(&entry.destination, &meta)?;
    if transaction_metadata(&entry.staged)?.is_some() {
        bail!(
            "staged path {} already exists; refusing to overwrite it",
            entry.staged.display()
        );
    }
    rename(&entry.destination, &entry.staged).with_context(|| {
        format!(
            "returning installed directory {} to staging {}",
            entry.destination.display(),
            entry.staged.display()
        )
    })?;
    Ok(())
}

fn restore_backup(
    entry: &CommitEntry,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<bool> {
    let Some(backup) = entry.backup.as_deref() else {
        return Ok(false);
    };
    let Some(meta) = transaction_metadata(backup)? else {
        if entry.original_moved || entry.backup_attempted {
            bail!(
                "backup {} is missing after a backup rename was attempted; original recovery is uncertain",
                backup.display()
            );
        }
        bail!(
            "original directory {} is missing and no backup exists",
            entry.destination.display()
        );
    };
    ensure_transaction_directory(backup, &meta)?;
    if transaction_metadata(&entry.destination)?.is_some() {
        bail!(
            "destination {} is still occupied; preserving both it and backup {}",
            entry.destination.display(),
            backup.display()
        );
    }
    rename(backup, &entry.destination).with_context(|| {
        format!(
            "restoring map audio backup {} to {}",
            backup.display(),
            entry.destination.display()
        )
    })?;
    Ok(true)
}

fn cleanup_empty_backup_root(entry: &CommitEntry, failures: &mut Vec<String>) {
    let Some(root) = entry.backup_root.as_deref() else {
        return;
    };
    let backup_gone = match entry.backup.as_deref() {
        Some(backup) => match transaction_metadata(backup) {
            Ok(None) => true,
            Ok(Some(_)) => false,
            Err(error) => {
                failures.push(format!("{error:#}"));
                false
            }
        },
        None => true,
    };
    if !backup_gone {
        return;
    }
    match transaction_metadata(root) {
        Ok(Some(meta)) => {
            if let Err(error) = ensure_transaction_directory(root, &meta) {
                failures.push(format!("{error:#}"));
                return;
            }
            // Do not recursively delete a recovery directory: an unrelated
            // file appearing here must survive and be reported instead.
            if let Err(error) = std::fs::remove_dir(root) {
                failures.push(format!(
                    "could not remove empty backup directory {}: {error}",
                    root.display()
                ));
            }
        }
        Ok(None) => {}
        Err(error) => failures.push(format!("{error:#}")),
    }
}

fn rollback_entries(
    entries: &mut [CommitEntry],
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Vec<String> {
    let mut failures = Vec::new();
    for entry in entries.iter_mut().rev() {
        if entry.installed {
            match move_installed_back(entry, rename) {
                Ok(()) => entry.installed = false,
                Err(error) => failures.push(format!("{error:#}")),
            }
        }
        if entry.backup.is_some() {
            match restore_backup(entry, rename) {
                Ok(restored) => {
                    if restored {
                        entry.original_moved = false;
                    }
                }
                Err(error) => failures.push(format!("{error:#}")),
            }
        } else if !entry.destination_existed && !entry.original_moved && !entry.installed {
            match transaction_metadata(&entry.destination) {
                Ok(Some(_)) => failures.push(format!(
                    "destination {} appeared during the transaction; leaving it untouched",
                    entry.destination.display()
                )),
                Ok(None) => {}
                Err(error) => failures.push(format!("{error:#}")),
            }
        }
        cleanup_empty_backup_root(entry, &mut failures);
    }
    failures
}

fn cleanup_committed(entries: &[CommitEntry]) -> Vec<String> {
    let mut failures = Vec::new();
    for entry in entries {
        let (Some(root), Some(backup)) = (entry.backup_root.as_deref(), entry.backup.as_deref())
        else {
            continue;
        };
        match transaction_metadata(backup) {
            Ok(Some(meta)) => {
                if let Err(error) = ensure_transaction_directory(backup, &meta) {
                    failures.push(format!("{error:#}"));
                    continue;
                }
                // This is the original saved only for a fully committed
                // transaction. Never use this recursive cleanup on rollback.
                if let Err(error) = std::fs::remove_dir_all(backup) {
                    failures.push(format!(
                        "could not remove backup {} after successful commit: {error}; inspect {}",
                        backup.display(),
                        backup.display()
                    ));
                    continue;
                }
            }
            Ok(None) => {
                failures.push(format!(
                    "backup {} is missing after successful commit",
                    backup.display()
                ));
                continue;
            }
            Err(error) => {
                failures.push(format!("{error:#}"));
                continue;
            }
        }
        match transaction_metadata(root) {
            Ok(Some(meta)) => {
                if let Err(error) = ensure_transaction_directory(root, &meta) {
                    failures.push(format!("{error:#}"));
                    continue;
                }
                if let Err(error) = std::fs::remove_dir(root) {
                    failures.push(format!(
                        "could not remove backup directory {} after successful commit: {error}",
                        root.display()
                    ));
                }
            }
            Ok(None) => {}
            Err(error) => failures.push(format!("{error:#}")),
        }
    }
    failures
}

fn with_recovery(error: anyhow::Error, failures: Vec<String>) -> anyhow::Error {
    if failures.is_empty() {
        error
    } else {
        anyhow::anyhow!(
            "{error:#}; rollback recovery failed: {}",
            failures.join("; ")
        )
    }
}

/// Commit directory pairs with in-process failure rollback. This is not a
/// crash-atomic two-directory transaction: power loss between renames needs
/// separate recovery and is not claimed here.
fn commit_directories(pairs: &[(PathBuf, PathBuf)]) -> Result<()> {
    commit_directories_with(pairs, |from, to| std::fs::rename(from, to))
}

fn commit_directories_with(
    pairs: &[(PathBuf, PathBuf)],
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    validate_transaction_paths(pairs)?;
    let mut entries: Vec<CommitEntry> = pairs.iter().map(CommitEntry::new).collect();
    let result = (|| -> Result<()> {
        for entry in &mut entries {
            let destination_meta = transaction_metadata(&entry.destination)?;
            entry.destination_existed = destination_meta.is_some();
            if let Some(meta) = destination_meta {
                ensure_transaction_directory(&entry.destination, &meta)?;
                let parent = entry
                    .destination
                    .parent()
                    .context("map output has no parent")?;
                // Persist a unique backup container. In particular, do not let
                // TempDir::drop delete the only original after a failed rename.
                let root = tempfile::tempdir_in(parent)?.keep();
                let backup = root.join("original");
                entry.backup_root = Some(root);
                entry.backup = Some(backup.clone());
                entry.backup_attempted = true;
                rename(&entry.destination, &backup).with_context(|| {
                    format!(
                        "backing up map audio directory {} to {}",
                        entry.destination.display(),
                        backup.display()
                    )
                })?;
                entry.original_moved = true;
            }
            rename(&entry.staged, &entry.destination).with_context(|| {
                format!(
                    "installing staged map audio directory {} at {}",
                    entry.staged.display(),
                    entry.destination.display()
                )
            })?;
            entry.installed = true;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let recovery = rollback_entries(&mut entries, &mut rename);
        return Err(with_recovery(error, recovery));
    }
    let cleanup = cleanup_committed(&entries);
    if cleanup.is_empty() {
        Ok(())
    } else {
        Err(anyhow::anyhow!(
            "map audio directories were committed, but backup cleanup failed: {}",
            cleanup.join("; ")
        ))
    }
}

fn refresh_in_place(input: &Path, out: &Path) -> Result<Option<crate::ports::RulesPackage>> {
    let src = crate::source::read(input)?;
    let manifest_path = out.join("package.json");
    let report_path = out.join("import-report.json");
    let old_manifest = std::fs::read(&manifest_path)?;
    let old_report = std::fs::read(&report_path)?;
    let mut manifest: Value = serde_json::from_slice(&old_manifest)?;
    let mut report: Value = serde_json::from_slice(&old_report)?;
    let namespace = crate::namespace_for(&src.name)?;
    ensure!(
        manifest["id"] == namespace
            && report["package"]["id"] == namespace
            && report["source"]["sha256"] == src.sha256,
        "native map identity/archive hash does not match this original"
    );
    let version = manifest["version"]
        .as_str()
        .context("map version missing")?
        .to_owned();
    let root = out.canonicalize()?;
    let child = |base: &Path, name: &str| -> Result<std::path::PathBuf> {
        ensure!(
            !name.is_empty()
                && Path::new(name)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "unsafe native map path"
        );
        let path = base.join(name).canonicalize()?;
        ensure!(
            path.starts_with(&root),
            "native map path escapes its package"
        );
        Ok(path)
    };
    let mut maps = Vec::new();
    let mut seeds = Vec::new();
    for provide in manifest["provides"]
        .as_array()
        .context("map providers missing")?
        .iter()
        .filter(|p| p["kind"] == "map")
    {
        let id = provide["id"].as_str().context("map id missing")?;
        let bundle_path = child(
            out,
            provide["file"]
                .as_str()
                .context("map bundle path missing")?,
        )?;
        let bundle: Value = serde_json::from_slice(&std::fs::read(&bundle_path)?)?;
        let entry = bundle["maps"]
            .as_array()
            .context("native bundle maps missing")?
            .iter()
            .find(|m| m["id"] == id)
            .context("map absent from native bundle")?;
        let scene_path = child(
            bundle_path.parent().unwrap(),
            entry["file"]
                .as_str()
                .context("native scene path missing")?,
        )?;
        let raw = std::fs::read(&scene_path)?;
        let scene: Value = serde_json::from_slice(&raw)?;
        ensure!(scene["id"] == id, "native scene identity mismatch");
        let prefix = format!("map {id} from ");
        let missions = report["diagnostics"]
            .as_array()
            .context("original import mission evidence missing")?
            .iter()
            .filter_map(|v| v.as_str()?.strip_prefix(&prefix))
            .collect::<Vec<_>>();
        ensure!(
            missions.len() == 1 && src.get(missions[0]).is_some(),
            "source mission identity missing/ambiguous"
        );
        seeds.push(json!({"map":id,"scene":scene_path.strip_prefix(&root)?.to_string_lossy(),"scene_sha256":crate::source::hash(&raw),"mission":missions[0]}));
        maps.push((id.to_owned(), missions[0].to_owned(), scene));
    }
    ensure!(!maps.is_empty(), "native map package has no maps");
    let mut provides = manifest["provides"].as_array().unwrap().clone();
    let result = export(input, out, &namespace, &version, &maps, &mut provides, None)?;
    let rules = result
        .rules
        .as_ref()
        .context("no supported audio emitters found")?;
    manifest["provides"] = json!(provides);
    let companions = manifest
        .as_object_mut()
        .unwrap()
        .entry("companions")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .context("invalid map companions")?;
    ensure!(
        !companions.iter().any(|v| v == &json!(rules.id)),
        "audio companion already attached"
    );
    companions.push(json!(rules.id));
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;
    let check = bri_package_runtime::check::check(
        &out.parent()
            .context("map output has no parent")?
            .join(&rules.dir),
    );
    ensure!(
        check.ok,
        "refreshed map audio failed native admission: {check}"
    );
    let prefixes = maps
        .iter()
        .flat_map(|(map, mission, _)| {
            result
                .covered
                .get(map)
                .into_iter()
                .flatten()
                .map(move |index| {
                    format!("Map {map} from {mission}, node {index}, class audioemitter,")
                })
        })
        .collect::<Vec<_>>();
    report["unsupported"]
        .as_array_mut()
        .context("unsupported report missing")?
        .retain(|f| {
            !f["detail"]
                .as_str()
                .is_some_and(|d| prefixes.iter().any(|p| d.starts_with(p)))
        });
    report["summary"]["unsupported"] = json!(report["unsupported"].as_array().unwrap().len());
    report["diagnostics"]
        .as_array_mut()
        .unwrap()
        .extend(result.diagnostics.iter().map(|s| json!(s)));
    report["diagnostics"].as_array_mut().unwrap().push(json!("Audio-only refresh: original geometry and whole-import generation identity retained; see map-audio-refresh.json."));
    report["ports"]
        .as_array_mut()
        .context("ports report missing")?
        .push(serde_json::to_value(applied(&src, rules.clone()))?);
    let weapons: Value = serde_json::from_slice(&std::fs::read(out.join("assets/weapons.json"))?)?;
    let files = report["package"]["files"]
        .as_array_mut()
        .context("package file inventory missing")?;
    for name in [
        "assets/weapons.json",
        "map-audio-provenance.json",
        "map-audio-refresh.json",
    ] {
        files.push(json!(name));
    }
    for sound in weapons["sounds"]
        .as_object()
        .context("sound inventory missing")?
        .values()
    {
        files.push(json!(format!(
            "assets/{}",
            sound["file"].as_str().context("sound file missing")?
        )));
    }
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    std::fs::write(
        out.join("map-audio-refresh.json"),
        serde_json::to_vec_pretty(&json!({
            "schema_version":1,"source_archive_sha256":src.sha256,"seed_manifest_sha256":crate::source::hash(&old_manifest),
            "seed_import_report_sha256":crate::source::hash(&old_report),"scenes":seeds,"covered":result.covered,
            "note":"Audio-only augmentation of a private verified seed. Original geometry/source and whole-import generation receipt are not restamped."
        }))?,
    )?;
    if out.join("IMPORT-REPORT.md").is_file() {
        use std::io::Write;
        writeln!(
            std::fs::OpenOptions::new()
                .append(true)
                .open(out.join("IMPORT-REPORT.md"))?,
            "\n## Audio-only refresh\nSupported AudioEmitter findings above are superseded by current import-report.json and map-audio-refresh.json. Original geometry generation identity is retained."
        )?;
    }
    Ok(result.rules)
}

pub(crate) fn applied(
    src: &crate::source::Source,
    rules: crate::ports::RulesPackage,
) -> crate::ports::Applied {
    crate::ports::Applied {
        addon:src.name.clone(),port:"literal-map-audio".into(),status:"partial".into(),applied:true,
        copy:"unlisted".into(),covers:vec![],values:BTreeMap::new(),files_changed:vec!["assets/weapons.json".into()],
        rules:Some(rules),reason:None,notes:"Bounded literal AudioEmitter adaptation; unsupported semantics remain explicit diagnostics.".into(),
        handled:Default::default(),prefs:Default::default(),replaces:vec![],
    }
}

#[derive(Default)]
pub struct Export {
    pub covered: BTreeMap<String, BTreeSet<usize>>,
    pub diagnostics: Vec<String>,
    pub files: usize,
    pub rules: Option<crate::ports::RulesPackage>,
}

fn number(fields: &BTreeMap<String, String>, key: &str, default: f32) -> Result<f32> {
    let n = fields
        .get(key)
        .map(|v| v.trim().parse::<f32>())
        .transpose()?
        .unwrap_or(default);
    ensure!(n.is_finite(), "non-finite {key}");
    Ok(n)
}

fn flag(fields: &BTreeMap<String, String>, key: &str, default: bool) -> Result<bool> {
    match fields
        .get(key)
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        None => Ok(default),
        Some("1" | "true") => Ok(true),
        Some("0" | "false") => Ok(false),
        _ => bail!("nonliteral flag {key}"),
    }
}

struct Emitter {
    profile: String,
    source: String,
    bytes: Vec<u8>,
    volume: f32,
    spatial: Option<bri_weapons::SoundSpatial>,
    exterior: bool,
    position: [f32; 3],
}

fn emitter(
    src: &crate::source::Source,
    declarations: &Declarations,
    map: &str,
    mission: &str,
    node: &Node,
) -> Result<Emitter> {
    let p = &node.properties;
    let supported = [
        "source_class",
        "profile",
        "filename",
        "description",
        "useprofiledescription",
        "islooping",
        "is3d",
        "loopcount",
        "minloopgap",
        "maxloopgap",
        "volume",
        "type",
        "referencedistance",
        "maxdistance",
        "coneinsideangle",
        "coneoutsideangle",
        "coneoutsidevolume",
        "conevector",
        "outsideambient",
        "position",
        "rotation",
        "scale",
        "enablevisualfeedback",
        "locked",
    ];
    for key in p.keys() {
        ensure!(
            supported.contains(&key.as_str()),
            "unsupported emitter field {key}"
        );
    }
    ensure!(
        !node.name.trim().is_empty(),
        "unnamed emitter has no stable authored identity"
    );
    ensure!(
        !flag(p, "useprofiledescription", false)?,
        "profile-description playback not yet adapted"
    );
    ensure!(
        p.get("description").is_none_or(|v| v.trim().is_empty()),
        "explicit description playback not yet adapted"
    );
    ensure!(
        flag(p, "islooping", false)?,
        "nonlooping map emitter not yet adapted"
    );
    ensure!(
        number(p, "loopcount", -1.)? == -1.
            && number(p, "minloopgap", 0.)? == 0.
            && number(p, "maxloopgap", 0.)? == 0.,
        "finite loop counts or scheduled loop gaps not yet adapted"
    );
    ensure!(
        p.contains_key("type") && number(p, "type", 2.)? == 2.,
        "non-effects audio channel not yet adapted"
    );
    let inside = number(p, "coneinsideangle", 360.)?;
    let outside = number(p, "coneoutsideangle", 360.)?;
    let outer_gain = number(p, "coneoutsidevolume", 1.)?;
    ensure!(
        (0.0..=360.0).contains(&inside)
            && (inside..=360.0).contains(&outside)
            && (0.0..=1.0).contains(&outer_gain),
        "invalid sound cone"
    );
    // Full-sphere inner cone, or unity outside gain, is angularly neutral.
    // A non-neutral source needs a real directional consumer, never flattening.
    ensure!(
        inside == 360. || outer_gain == 1.,
        "non-neutral directional cone not yet adapted"
    );
    let volume = number(p, "volume", 1.)?;
    ensure!((0.0..=1.0).contains(&volume), "invalid emitter volume");
    let spatial = if flag(p, "is3d", true)? {
        let reference_distance = number(p, "referencedistance", 1.)?;
        let max_distance = number(p, "maxdistance", 100.)?;
        ensure!(
            reference_distance >= 0.01
                && max_distance >= reference_distance
                && max_distance <= 20000.,
            "unsupported or invalid reference/max distance"
        );
        Some(bri_weapons::SoundSpatial {
            reference_distance,
            max_distance,
        })
    } else {
        None
    };
    let direct = p.get("filename").filter(|v| !v.trim().is_empty());
    let (origin, file) = if let Some(file) = direct {
        (mission, file.as_str())
    } else {
        let profile = p.get("profile").context("no filename or profile")?;
        let d = declarations
            .entries
            .iter()
            .rev()
            .find(|d| {
                d.class.eq_ignore_ascii_case("AudioProfile") && d.name.eq_ignore_ascii_case(profile)
            })
            .context("profile has no literal declaration in this Add-On")?;
        (
            d.source.as_str(),
            d.fields
                .get("filename")
                .context("profile has no filename")?
                .as_str(),
        )
    };
    let source = crate::file_named(src, &BTreeMap::new(), origin, file);
    ensure!(
        !source.starts_with('/') && !source.contains(':') && !source.split('/').any(|s| s == ".."),
        "sound path escapes its virtual content root"
    );
    let extension = Path::new(&source)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    ensure!(
        extension.eq_ignore_ascii_case("wav") || extension.eq_ignore_ascii_case("ogg"),
        "emitter needs a native-supported WAV or Ogg recording"
    );
    let bytes = src
        .get(&source)
        .context("recording is not supplied by this Add-On")?
        .bytes
        .clone();
    ensure!(
        !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024,
        "recording exceeds native sound resource limit"
    );
    ensure!(
        node.transform.iter().all(|n| n.is_finite()),
        "non-finite emitter transform"
    );
    // Native scene transforms already carry the Torque-to-Y-up conversion,
    // matching the existing map particle-emitter export's placement frame.
    let position = glam::Mat4::from_cols_array(&node.transform)
        .transform_point3(glam::Vec3::ZERO)
        .to_array();
    let profile = format!("{map}/sound/{}", crate::namespace_for(&node.name)?);
    ensure!(
        profile.len() <= 128,
        "authored emitter identity exceeds sound limit"
    );
    Ok(Emitter {
        profile,
        source,
        bytes,
        volume,
        spatial,
        exterior: flag(p, "outsideambient", true)?,
        position,
    })
}

/// Add assets and an actual per-map, start-once rule consumer before returning
/// any supported source-node exemptions to the outer importer report.
pub fn export(
    input: &Path,
    out: &Path,
    namespace: &str,
    version: &str,
    maps: &[(String, String, Value)],
    provides: &mut Vec<Value>,
    fresh_rules_sources: Option<&[&Path]>,
) -> Result<Export> {
    let mut result = Export::default();
    if !maps.iter().any(|(_, _, scene)| {
        scene["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|n| n["properties"]["source_class"] == "audioemitter")
    }) {
        return Ok(result);
    }
    let src = crate::source::read(input)?;
    let mut declarations = Declarations::default();
    for file in src
        .files
        .values()
        .filter(|f| f.path.to_ascii_lowercase().ends_with(".cs"))
    {
        if let Err(error) = declarations.read_classes(
            &decode_utf8_or_windows_1252(&file.bytes),
            &file.path,
            &["AudioProfile"],
        ) {
            result.diagnostics.push(format!(
                "{}: literal audio declarations incomplete: {error:#}",
                file.path
            ));
        }
    }
    result
        .diagnostics
        .extend(declarations.diagnostics.iter().cloned());
    let mut sounds = BTreeMap::new();
    let mut by_map = BTreeMap::<String, Vec<Value>>::new();
    let mut ambient_keys = BTreeSet::new();
    let mut receipts = Vec::new();
    let mut clips = BTreeMap::new();
    for (map, mission, value) in maps {
        let scene: Scene = serde_json::from_value(value.clone())?;
        let mut names = BTreeSet::new();
        for (index, node) in scene.nodes.iter().enumerate().filter(|(_, n)| {
            n.properties
                .get("source_class")
                .is_some_and(|c| c == "audioemitter")
        }) {
            let converted = emitter(&src, &declarations, map, mission, node).and_then(|e| {
                ensure!(
                    names.insert(e.profile.clone()),
                    "duplicate authored emitter identity"
                );
                ensure!(
                    by_map.get(map).map_or(0, Vec::len) < 16,
                    "more than sixteen ambient emitters on one map"
                );
                Ok(e)
            });
            let e = match converted {
                Ok(e) => e,
                Err(error) => {
                    result.diagnostics.push(format!(
                        "Map {map}, audio node {index} '{}': {error:#}",
                        node.name
                    ));
                    continue;
                }
            };
            let hash = crate::source::hash(&e.bytes);
            let extension = Path::new(&e.source)
                .extension()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            let clip = format!("map-audio/{hash}.{extension}");
            clips.insert(clip.clone(), e.bytes);
            let mut sound = json!({"file":clip,"volume":e.volume,"looping":true,"music":true});
            if let Some(spatial) = e.spatial {
                sound["spatial"] = serde_json::to_value(spatial)?;
            }
            if e.exterior {
                sound["environment"] = json!("exterior");
            }
            sounds.insert(e.profile.clone(), sound);
            // Ambient keys are <=32 bytes; full source/profile identities often
            // exceed that. Keep identity in track/provenance, not the loop key.
            let key = format!(
                "map_audio/{}",
                &crate::source::hash(e.profile.as_bytes())[..20]
            );
            ensure!(
                ambient_keys.insert(key.clone()),
                "map ambient key identity collision"
            );
            by_map.entry(map.clone()).or_default().push(json!({
                "key": key, "track":e.profile,
                "at":e.spatial.map(|_| e.position),
            }));
            receipts.push(json!({"map":map,"mission":mission,"node":index,"name":node.name,
                "profile":e.profile,"ambient_key":key,"source":e.source,"sha256":hash,"position":e.position,
                "spatial":e.spatial,"volume":e.volume,"outside_ambient":e.exterior,
                "authored_properties":node.properties,
                "cone":"angularly neutral; no directional approximation",
                "limits":"Exterior shelter uses bounded native physical-geometry exposure, not original interior-audio-manager fidelity."}));
            result.covered.entry(map.clone()).or_default().insert(index);
        }
    }
    if !sounds.is_empty() {
        let rules_id = format!("{namespace}_ambience_rules");
        let requested_rules = out
            .parent()
            .context("map output has no parent")?
            .join(&rules_id);
        let rules = if let Some(sources) = fresh_rules_sources {
            bri_package::path::fresh_destination(&requested_rules, sources)
        } else {
            bri_package::path::protected_destination(&requested_rules, &[input, out])
        }
        .map_err(anyhow::Error::msg)?;
        if rules.exists() {
            let path =
                bri_package::path::inside(&rules, "package.json").map_err(anyhow::Error::msg)?;
            let prior: Value =
                serde_json::from_slice(&bri_files::read_file_bounded(&path, 4 << 20)?)?;
            ensure!(
                prior["id"] == rules_id && prior["provenance"]["generator"] == "literal-map-audio",
                "refusing to overwrite an unrelated rules package"
            );
        }

        let assets = bri_package::path::inside(out, "assets").map_err(anyhow::Error::msg)?;
        let sound_pack =
            bri_package::path::inside(out, "assets/weapons.json").map_err(anyhow::Error::msg)?;
        ensure!(
            std::fs::symlink_metadata(&sound_pack)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "map audio must not overwrite an existing native sound pack"
        );
        let clips_dir =
            bri_package::path::inside(out, "assets/map-audio").map_err(anyhow::Error::msg)?;
        std::fs::create_dir_all(&clips_dir)?;
        for (file, bytes) in clips {
            let path = bri_package::path::inside(&assets, &file).map_err(anyhow::Error::msg)?;
            bri_files::create_new(&path, &bytes)?;
            result.files += 1;
        }
        bri_files::create_new(
            &sound_pack,
            &serde_json::to_vec_pretty(&json!({
                "schema_version":bri_weapons::SCHEMA,"id":namespace,"sounds":sounds,
            }))?,
        )?;
        let mut script = String::from("fn map_beds() {\n");
        for (map, beds) in by_map {
            // JSON object keys need Rhai map syntax; values are literal IDs,
            // native coordinates and null for nonpositional playback only.
            let beds = beds
                .iter()
                .map(|bed| {
                    format!(
                        "#{{key:{},track:{},at:{}}}",
                        bed["key"],
                        bed["track"],
                        if bed["at"].is_null() {
                            "()".into()
                        } else {
                            bed["at"].to_string()
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            script.push_str(&format!(
                "if map_id() == {} {{ return [{beds}]; }}\n",
                serde_json::to_string(&map)?
            ));
        }
        script.push_str("[]\n}\nfn start_beds() {\nif get(\"started\") { return; }\nfor bed in map_beds() {\nlet options = #{fade:0.25};\nif bed.at != () { options.at = bed.at; }\nplay_ambient_all(bed.key, bed.track, options);\n}\nset(\"started\",true);\n}\nfn on_tick() { start_beds(); }\n");
        if fresh_rules_sources.is_some() || !rules.exists() {
            std::fs::create_dir(&rules)?;
        }
        // The explicit audio refresh can update its own prior generated rules.
        // Atomic name replacement cannot truncate another file's hard link.
        let write = |name: &str, bytes: &[u8]| -> Result<()> {
            let path = bri_package::path::inside(&rules, name).map_err(anyhow::Error::msg)?;
            if fresh_rules_sources.is_some() {
                bri_files::create_new(&path, bytes)?;
            } else {
                bri_files::replace(&path, bytes)?;
            }
            Ok(())
        };
        write("map-audio.rhai", script.as_bytes())?;
        write(
            "map-audio-behaviour.json",
            &serde_json::to_vec_pretty(&json!({
                "schema_version":1,"script":"map-audio.rhai","tick_interval":120,
                "state":{"global":{"started":{"default":false,"persist":false}}}
            }))?,
        )?;
        write(
            "package.json",
            &serde_json::to_vec_pretty(&json!({
                "schema_version":1,"id":rules_id,"version":version,"api":1,
                "name":"Authored map ambience policy","authors":["Blockland ReImagined"],"license":"CC0-1.0",
                "provenance":{"source":"original native policy generated from literal mission emitters","generator":"literal-map-audio"},
                "dependencies":{namespace:format!("={version}")},"capabilities":["effects"],
                "provides":[
                    {"kind":"script","id":format!("{rules_id}:script/map-audio"),"file":"map-audio.rhai"},
                    {"kind":"behaviour","id":format!("{rules_id}:behaviour/map-audio"),"file":"map-audio-behaviour.json"}
                ]
            }))?,
        )?;
        provides.push(json!({"kind":"weapons","id":format!("{namespace}:weapons/map-audio"),"file":"assets/weapons.json"}));
        result.rules = Some(crate::ports::RulesPackage {
            id: rules_id.clone(),
            dir: rules_id.clone(),
            packages_json_entry: json!({"id":rules_id,"version":version,"side":"server","dir":format!("addons/{rules_id}")}),
            files: vec![
                "package.json".into(),
                "map-audio.rhai".into(),
                "map-audio-behaviour.json".into(),
            ],
        });
        result.files += 4;
    }
    let provenance_path =
        bri_package::path::inside(out, "map-audio-provenance.json").map_err(anyhow::Error::msg)?;
    let provenance = serde_json::to_vec_pretty(&json!({
        "schema_version":1,"source_archive_sha256":src.sha256,"sources":receipts,
        "diagnostics":result.diagnostics,"license":"Original map package provenance; no relicensing of original recordings",
        "evidence":"Source mission/profile literals; cone/outsideAmbient interpretation also supported by related-family OpenMBU legacy code, not original Blockland binary proof",
    }))?;
    if fresh_rules_sources.is_some() {
        bri_files::create_new(&provenance_path, &provenance)?;
    } else {
        bri_files::replace(&provenance_path, &provenance)?;
    }
    result.files += 1;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend(164u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(128u32.to_le_bytes());
        for i in 0..64 {
            bytes.extend((if i % 2 == 0 { 8192i16 } else { -8192i16 }).to_le_bytes());
        }
        bytes
    }

    fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn visit(root: &Path, directory: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let entry = entry.unwrap();
                let relative = entry
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let meta = std::fs::symlink_metadata(entry.path()).unwrap();
                if meta.is_dir() {
                    out.insert(format!("{relative}/"), Vec::new());
                    visit(root, &entry.path(), out);
                } else {
                    out.insert(relative, std::fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(root, root, &mut out);
        out
    }

    #[test]
    fn literal_profile_and_direct_recordings_get_real_consumers_but_unsupported_nodes_do_not() {
        let temp = tempfile::tempdir().unwrap();
        let input = temp.path().join("Map_Audio");
        let out = temp.path().join("native");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let raw = wav();
        std::fs::write(input.join("tone.wav"), &raw).unwrap();
        std::fs::write(input.join("resources.cs"),
            r#"datablock AudioProfile(RiverSound) { filename = "./tone.wav"; description = AudioDefaultLooping3d; preload = true; };"#).unwrap();
        let node = |name: &str, properties: Value| {
            json!({
                "name":name, "parent":null, "kind":"unadapted", "asset":null,
                "transform":glam::Mat4::from_translation(glam::Vec3::new(2.,3.,-4.)).to_cols_array(),
                "properties":properties,
            })
        };
        let mut p = json!({"source_class":"audioemitter","profile":"RiverSound", "islooping":"1",
            "type":"2","is3d":"1","volume":"0.8","referencedistance":"80","maxdistance":"300",
            "coneinsideangle":"360","coneoutsideangle":"360","coneoutsidevolume":"0.25"});
        let a = node("River", p.clone());
        p["filename"] = json!("./tone.wav");
        p["profile"] = json!("");
        p["referencedistance"] = json!("9521");
        p["maxdistance"] = json!("9521.01");
        p["coneinsideangle"] = json!("90");
        p["coneoutsideangle"] = json!("120");
        p["coneoutsidevolume"] = json!("1");
        p["outsideambient"] = json!("0");
        let b = node("Crickets", p.clone());
        p["coneoutsidevolume"] = json!("0.2");
        let c = node("Directional", p.clone());
        p["coneoutsidevolume"] = json!("1");
        p["maxloopgap"] = json!("10");
        let d = node("Scheduled", p);
        let maps = vec![(
            "audio:map/long_original_mission_identity".into(),
            "Add-Ons/Map_Audio/test.mis".into(),
            json!({"schema_version":1,"id":"audio:map/long_original_mission_identity","name":"Audio fixture","nodes":[a,b,c,d]}),
        )];
        let mut provides = Vec::new();
        let result = export(
            &input,
            &out,
            "audio",
            "1.0.0",
            &maps,
            &mut provides,
            Some(&[&input]),
        )
        .unwrap();
        // A second fresh import with the same namespace must not modify an
        // existing sibling generated rules package, even if it looks ours.
        let rules_manifest = temp.path().join("audio_ambience_rules/package.json");
        let old_rules = std::fs::read(&rules_manifest).unwrap();
        let next = temp.path().join("another-native");
        std::fs::create_dir(&next).unwrap();
        assert!(
            export(
                &input,
                &next,
                "audio",
                "1.0.0",
                &maps,
                &mut Vec::new(),
                Some(&[&input])
            )
            .is_err()
        );
        assert!(!next.join("assets").exists());
        assert_eq!(std::fs::read(&rules_manifest).unwrap(), old_rules);
        assert_eq!(
            result.covered["audio:map/long_original_mission_identity"],
            BTreeSet::from([0, 1])
        );
        assert!(result.diagnostics.iter().any(|s| s.contains("non-neutral")));
        assert!(
            result
                .diagnostics
                .iter()
                .any(|s| s.contains("scheduled loop gaps"))
        );
        let pack =
            bri_weapons::Pack::from_json(&std::fs::read(out.join("assets/weapons.json")).unwrap())
                .unwrap();
        assert_eq!(pack.sounds.len(), 2);
        assert_eq!(
            pack.sounds["audio:map/long_original_mission_identity/sound/river"]
                .spatial
                .unwrap()
                .reference_distance,
            80.
        );
        assert_eq!(
            pack.sounds["audio:map/long_original_mission_identity/sound/crickets"].environment,
            None
        );
        for sound in pack.sounds.values() {
            assert_eq!(
                std::fs::read(out.join("assets").join(&sound.file)).unwrap(),
                raw
            );
        }
        std::fs::write(out.join("package.json"), serde_json::to_vec(&json!({
            "schema_version":1,"id":"audio","version":"1.0.0","api":1,"name":"Audio fixture",
            "authors":["synthetic fixture"],"license":"CC0-1.0","companions":["audio_ambience_rules"],"provides":provides,
        })).unwrap()).unwrap();
        let rules = result.rules.as_ref().unwrap();
        let check = bri_package_runtime::check::check(&temp.path().join(&rules.dir));
        assert!(check.ok, "{check}");
        let set = serde_json::from_value(json!({"schema_version":1,"packages":[{
            "id":"audio","version":"1.0.0","side":"shared","dir":"native"
        },{"id":rules.id,"version":"1.0.0","side":"server","dir":rules.dir}]}))
        .unwrap();
        let catalog = std::sync::Arc::new(
            bri_package_runtime::Catalog::load(temp.path(), &set, true).unwrap(),
        );
        let environment = bri_package::environment::Environment::load(temp.path(), &set).unwrap();
        assert_eq!(
            environment
                .client_packages()
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["audio"],
            "join payload must contain original assets, never server policy"
        );
        let session = |map: &str| {
            let simulation = bri_sim::simulation::Simulation::new(
                bri_world::World::new("Audio fixture".into(), map.into(), vec![[1.; 4]]),
                bri_sim::definitions::Definitions::default(),
                vec![],
            )
            .unwrap();
            let mut session = bri_sim::session::Session::new(simulation);
            session.set_map_id(map);
            session.set_weapon_pack(pack.clone()).unwrap();
            session.install_packages(catalog.clone(), None).unwrap();
            session
        };
        let beds = |s: &mut bri_sim::session::Session, owner| {
            let mut beds = s
                .take_private_notices()
                .into_iter()
                .filter_map(|(who, notice)| match notice {
                    bri_sim::session::Notice::Ambient(play) if who == owner => Some(play),
                    _ => None,
                })
                .collect::<Vec<_>>();
            beds.sort_by(|a, b| a.key.cmp(&b.key));
            beds
        };
        let mut s = session("audio:map/long_original_mission_identity");
        let a = s
            .join("First".into(), glam::Vec3::new(0., 4., 0.), true)
            .unwrap();
        for _ in 0..121 {
            s.step().unwrap();
        }
        let first = beds(&mut s, a);
        assert_eq!(first.len(), 2, "{:?}", s.package_diagnostics());
        assert!(first.iter().all(|bed| bed.at == Some([2., 3., -4.])));
        assert!(
            first
                .iter()
                .all(|bed| bed.key.len() <= 32 && bed.track.as_ref().unwrap().len() > 32),
            "long authored track identity must survive a bounded operation key"
        );
        for _ in 0..240 {
            s.step().unwrap();
        }
        assert!(
            beds(&mut s, a).is_empty(),
            "tick callbacks must not restart existing loops"
        );
        let b = s
            .join("Later".into(), glam::Vec3::new(1., 4., 0.), false)
            .unwrap();
        assert_eq!(
            beds(&mut s, b),
            first,
            "late join gets retained beds exactly once"
        );
        let mut other = session("audio:map/other");
        let p = other
            .join("Other map".into(), glam::Vec3::ZERO, true)
            .unwrap();
        other.step().unwrap();
        assert!(
            beds(&mut other, p).is_empty(),
            "map package must not play on another map"
        );
        let receipt: Value =
            serde_json::from_slice(&std::fs::read(out.join("map-audio-provenance.json")).unwrap())
                .unwrap();
        assert_eq!(receipt["sources"][0]["position"], json!([2., 3., -4.]));
        assert_eq!(receipt["sources"][0]["sha256"], crate::source::hash(&raw));
    }

    #[test]
    fn failed_refresh_rolls_back_and_is_retryable() {
        let temp = tempfile::tempdir().unwrap();
        let input = temp.path().join("Map_Audio");
        let out = temp.path().join("native");
        std::fs::create_dir_all(&input).unwrap();
        std::fs::create_dir_all(out.join("map")).unwrap();
        std::fs::write(input.join("tone.wav"), wav()).unwrap();
        std::fs::write(
            input.join("resources.cs"),
            r#"datablock AudioProfile(RiverSound) { filename = "./tone.wav"; description = AudioDefaultLooping3d; preload = true; };"#,
        )
        .unwrap();
        std::fs::write(input.join("test.mis"), "").unwrap();

        let map_id = "map_audio:map/test";
        let mission = "Add-Ons/Map_Audio/test.mis";
        let node = json!({
            "name": "River", "parent": null, "kind": "unadapted", "asset": null,
            "transform": glam::Mat4::from_translation(glam::Vec3::new(2., 3., -4.)).to_cols_array(),
            "properties": {
                "source_class": "audioemitter", "profile": "RiverSound", "filename": "./tone.wav",
                "islooping": "1", "type": "2", "is3d": "1", "volume": "0.8",
                "referencedistance": "80", "maxdistance": "300",
                "coneinsideangle": "360", "coneoutsideangle": "360", "coneoutsidevolume": "1",
                "outsideambient": "0"
            }
        });
        let spawn = json!({
            "name": "spawn.001", "parent": null, "kind": "spawn", "asset": null,
            "transform": glam::Mat4::from_translation(glam::Vec3::new(0., 0.1, 0.)).to_cols_array(),
            "properties": {}
        });
        std::fs::write(
            out.join("map/scene.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1, "id": map_id, "name": "Audio fixture", "nodes": [node, spawn]
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            out.join("map/bundle.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1,
                "maps": [{"id": map_id, "file": "scene.json"}]
            }))
            .unwrap(),
        )
        .unwrap();

        let source_sha = crate::source::read(&input).unwrap().sha256;
        std::fs::write(
            out.join("package.json"),
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1, "id": "map_audio", "version": "not-a-version", "api": 1,
                "name": "Audio fixture", "authors": ["synthetic fixture"], "license": "CC0-1.0",
                "companions": [],
                "provides": [{"kind": "map", "id": map_id, "file": "map/bundle.json"}]
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            out.join("import-report.json"),
            serde_json::to_vec_pretty(&json!({
                "package": {"id": "map_audio", "files": []},
                "source": {"sha256": source_sha},
                "diagnostics": [format!("map {map_id} from {mission}")],
                "unsupported": [],
                "ports": [],
                "summary": {"unsupported": 0}
            }))
            .unwrap(),
        )
        .unwrap();

        let before = snapshot(&out);
        let error = refresh(&input, &out).unwrap_err();
        assert!(
            format!("{error:#}").contains("native admission"),
            "{error:#}"
        );
        assert_eq!(snapshot(&out), before, "failed refresh changed the seed");
        assert!(
            !out.parent()
                .unwrap()
                .join("map_audio_ambience_rules")
                .exists()
        );

        let mut fixed: Value =
            serde_json::from_slice(&std::fs::read(out.join("package.json")).unwrap()).unwrap();
        fixed["version"] = json!("1.0.0");
        std::fs::write(
            out.join("package.json"),
            serde_json::to_vec_pretty(&fixed).unwrap(),
        )
        .unwrap();
        refresh(&input, &out).unwrap();
        assert!(out.join("assets/weapons.json").is_file());
        assert!(
            out.parent()
                .unwrap()
                .join("map_audio_ambience_rules/package.json")
                .is_file()
        );
    }

    #[test]
    fn second_install_failure_restores_originals_and_staging() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let rules = root.join("rules");
        let map = root.join("map");
        let staged_rules = root.join("staged-rules");
        let staged_map = root.join("staged-map");
        for (directory, name, contents) in [
            (&rules, "original-rules.txt", "old rules"),
            (&map, "original-map.txt", "old map"),
            (&staged_rules, "new-rules.txt", "new rules"),
            (&staged_map, "new-map.txt", "new map"),
        ] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(directory.join(name), contents).unwrap();
        }
        let pairs = vec![
            (staged_rules.clone(), rules.clone()),
            (staged_map.clone(), map.clone()),
        ];
        let old_rules = snapshot(&rules);
        let old_map = snapshot(&map);
        let new_rules = snapshot(&staged_rules);
        let new_map = snapshot(&staged_map);
        let mut failed_second_install = false;
        let error = commit_directories_with(&pairs, |from, to| {
            if from == staged_map.as_path() && !failed_second_install {
                failed_second_install = true;
                return Err(std::io::Error::other("injected second install failure"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();

        assert!(failed_second_install);
        let message = format!("{error:#}");
        assert!(
            message.contains("injected second install failure"),
            "{message}"
        );
        assert_eq!(snapshot(&rules), old_rules, "rules were not restored");
        assert_eq!(snapshot(&map), old_map, "map was not restored");
        assert_eq!(
            snapshot(&staged_rules),
            new_rules,
            "the first new directory was not returned to staging"
        );
        assert_eq!(snapshot(&staged_map), new_map);
        let mut names: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "map".to_string(),
                "rules".to_string(),
                "staged-map".to_string(),
                "staged-rules".to_string()
            ],
            "a backup or unrelated directory was left behind"
        );
    }

    #[test]
    fn rollback_recovery_failure_is_reported_and_backup_is_recoverable() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let destination = root.join("native");
        let staged = root.join("staged");
        std::fs::create_dir(&destination).unwrap();
        std::fs::create_dir(&staged).unwrap();
        std::fs::write(destination.join("original.txt"), "original").unwrap();
        std::fs::write(staged.join("new.txt"), "new").unwrap();
        let before = snapshot(&destination);
        let pairs = vec![(staged.clone(), destination.clone())];
        let mut install_failed = false;
        let mut restore_failed = false;
        let error = commit_directories_with(&pairs, |from, to| {
            if from == staged.as_path() && !install_failed {
                install_failed = true;
                return Err(std::io::Error::other("injected install failure"));
            }
            if to == destination.as_path() && !restore_failed {
                restore_failed = true;
                return Err(std::io::Error::other("injected restore failure"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();

        assert!(install_failed && restore_failed);
        let message = format!("{error:#}");
        assert!(message.contains("rollback recovery failed"), "{message}");
        assert!(message.contains("restoring map audio backup"), "{message}");
        assert!(transaction_metadata(&destination).unwrap().is_none());
        let backups: Vec<PathBuf> = std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.join("original/original.txt").is_file())
            .collect();
        assert_eq!(backups.len(), 1, "the original backup was not preserved");
        let backup = backups[0].join("original");
        assert_eq!(
            std::fs::read(backup.join("original.txt")).unwrap(),
            b"original"
        );
        std::fs::rename(backup, &destination).unwrap();
        assert_eq!(
            snapshot(&destination),
            before,
            "the preserved backup did not recover"
        );
    }

    #[test]
    fn transaction_rejects_file_destinations_and_overlapping_paths() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let staged = root.join("staged");
        std::fs::create_dir(&staged).unwrap();
        let file = root.join("not-a-directory");
        std::fs::write(&file, "keep").unwrap();
        let error = commit_directories_with(
            &[(staged.clone(), file.clone())],
            |_, _| -> std::io::Result<()> { panic!("rename must not be called") },
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("real directory"));
        assert_eq!(std::fs::read(&file).unwrap(), b"keep");

        let staged_a = root.join("staged-a");
        let staged_b = root.join("staged-b");
        let destination = root.join("destination");
        let nested = destination.join("nested");
        std::fs::create_dir(&staged_a).unwrap();
        std::fs::create_dir(&staged_b).unwrap();
        std::fs::create_dir_all(&nested).unwrap();
        let error = commit_directories_with(
            &[(staged_a, destination.clone()), (staged_b, nested.clone())],
            |_, _| -> std::io::Result<()> { panic!("rename must not be called") },
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("overlap"));
        assert!(nested.is_dir());
    }
}
