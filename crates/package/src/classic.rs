//! Classic Blockland Add-Ons the player drops into the content root's
//! [`DROP_DIR`], the way old `.bls` saves go in the saves folder. The game
//! never looks for a Blockland install: whatever zips (or folders) are in
//! that one folder are converted by the importer (`bri-import-addon`, run by
//! the game), each once, into an Add-On that starts off. A zip that changes
//! is converted again; one that is removed takes its conversion with it.
//! A dropped copy of an Add-On the game already ships (a bundled original,
//! [`crate::library::PackageInfo::bundled`]) is not converted: the shipped
//! one is never adopted, replaced or removed by this folder.
//! Add-Ons there are also each other's reference, so one that requires
//! another (`ForceRequiredAddOn`) finds it beside it.
//!
//! What was converted from what is kept in [`STATE_FILE`]: each dropped
//! Add-On's [`Stamp`] when it was converted, the pack schemas of the game
//! that converted it, the package it became, or why it could not be. A
//! conversion made for other schemas (an older game's, whose packs this one
//! cannot read) is made again, as a changed zip is. This module only plans ([`plan`]); the game runs the
//! importer and records the results.
use crate::library::{DROP_DIR, IMPORT_DIR, LegacyAddOn, Library};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// What was converted from the drop folder, under the content root.
pub const STATE_FILE: &str = "classic-imports.json";
pub const STATE_SCHEMA: u32 = 1;
/// Files of a dropped folder looked at for its [`Stamp`].
const MAX_STAMP_FILES: u64 = 20_000;

/// A dropped Add-On's size and time, which change when it is replaced or
/// edited: a zip's own, or a folder's files' total size, count and latest
/// time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamp {
    pub bytes: u64,
    pub files: u64,
    pub modified_ns: u128,
}

/// The [`Stamp`] of the zip or folder at `path`.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if bri_files::is_link(&meta) {
        return None;
    }
    let time = |m: &std::fs::Metadata| {
        m.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos())
    };
    if meta.is_file() {
        return Some(Stamp {
            bytes: meta.len(),
            files: 1,
            modified_ns: time(&meta),
        });
    }
    let mut out = Stamp {
        bytes: 0,
        files: 0,
        modified_ns: 0,
    };
    if !meta.is_dir() {
        return None;
    }
    let mut stack = vec![path.to_path_buf()];
    let mut dirs = 1;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?;
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            if bri_files::is_link(&meta) {
                return None;
            }
            if meta.is_dir() {
                dirs += 1;
                if dirs > MAX_STAMP_FILES {
                    return None;
                }
                stack.push(entry.path());
            } else if meta.is_file() {
                out.bytes = out.bytes.checked_add(meta.len())?;
                out.files += 1;
                out.modified_ns = out.modified_ns.max(time(&meta));
                if out.files > MAX_STAMP_FILES {
                    return None;
                }
            } else {
                return None;
            }
        }
    }
    Some(out)
}

/// One dropped Add-On's last conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// Its name as dropped (`Weapon_Shotgun`).
    pub name: String,
    pub stamp: Stamp,
    /// The package it became and its content-root-relative folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Why it could not be converted; tried again once it changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The pack schemas of the game that converted it; None for a
    /// conversion made before the game kept them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importer: Option<String>,
    /// The package the game ships as it, so it was not converted
    /// ([`Step::Included`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included: Option<String>,
}

/// [`STATE_FILE`]: records by lower-case name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub schema_version: u32,
    #[serde(default)]
    pub records: BTreeMap<String, Record>,
}

impl State {
    /// The root's state; empty when there is none or it does not read (the
    /// next sync then adopts what is already converted).
    pub fn load(root: &Path) -> Self {
        bri_files::read_file_bounded(&root.join(STATE_FILE), crate::library::MAX_MANIFEST_BYTES)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .filter(|s| s.schema_version == STATE_SCHEMA)
            .unwrap_or(Self {
                schema_version: STATE_SCHEMA,
                records: BTreeMap::new(),
            })
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let path = root.join(STATE_FILE);
        let bytes = serde_json::to_vec_pretty(self)?;
        anyhow::ensure!(
            bytes.len() as u64 <= crate::library::MAX_MANIFEST_BYTES,
            "Classic import state exceeds byte budget"
        );
        bri_files::replace(&path, &bytes).with_context(|| format!("Replacing {}", path.display()))
    }

    pub fn get(&self, name: &str) -> Option<&Record> {
        self.records.get(&name.to_ascii_lowercase())
    }

    pub fn set(&mut self, record: Record) {
        self.records
            .insert(record.name.to_ascii_lowercase(), record);
    }

    pub fn forget(&mut self, name: &str) {
        self.records.remove(&name.to_ascii_lowercase());
    }

    /// Whether `legacy`'s last conversion failed and it has not changed
    /// since: its error.
    pub fn failed(&self, legacy: &LegacyAddOn) -> Option<&str> {
        let record = self.get(&legacy.name)?;
        (legacy.imported_as.is_none() && Some(record.stamp) == stamp(&legacy.path))
            .then_some(record.error.as_deref())
            .flatten()
    }

    /// The installed package `legacy` became when it was a zip already in
    /// the game's own format: such a zip keeps its own provenance, so the
    /// record is what ties it to its package. None once it changes.
    pub fn installed_as<'a>(&'a self, legacy: &LegacyAddOn, library: &Library) -> Option<&'a str> {
        let record = self.get(&legacy.name)?;
        (record.error.is_none() && Some(record.stamp) == stamp(&legacy.path))
            .then(|| Self::owned_conversion(record, library))
            .flatten()
    }

    // The record's directory is part of its authority, not just a matching
    // ID that might now belong to some unrelated installation. The previous
    // native conversion remains owned even after the dropped ZIP changes.
    fn owned_conversion<'a>(record: &'a Record, library: &Library) -> Option<&'a str> {
        let id = record.id.as_deref()?;
        let dir = record.dir.as_deref()?;
        (dir.starts_with(&format!("{IMPORT_DIR}/"))
            && library
                .get(id)
                .is_some_and(|entry| entry.package.dir == dir)
            && !library.shipped(id))
        .then_some(id)
    }
}

/// One thing the game does to bring its conversions in line with the drop
/// folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Convert a dropped Add-On in place of `replaces`, the package an
    /// earlier copy of it became ([`Library::install_staged`]).
    Import {
        name: String,
        path: std::path::PathBuf,
        stamp: Stamp,
        replaces: Option<String>,
    },
    /// Remove the package `id` (in `dir`), converted from an Add-On no
    /// longer in the folder.
    Remove {
        name: String,
        id: String,
        dir: String,
    },
    /// Remember that `id` is the conversion of `name` as it is now: a
    /// conversion the player made before the game kept records.
    Adopt {
        name: String,
        id: String,
        stamp: Stamp,
    },
    /// Tell the player `name` is already included: the game ships it as
    /// `id`, so it is not converted. Remembered, so it is said once.
    Included {
        name: String,
        id: String,
        stamp: Stamp,
    },
}

/// What brings the root's conversions in line with its drop folder, for a
/// game that reads the pack schemas `importer`: a zip changed since its
/// conversion, or converted for other schemas, is converted again.
/// Removals come first, so a folder an Add-On taken out held is free
/// before a new conversion may take its name.
pub fn plan(library: &Library, state: &State, importer: &str) -> Vec<Step> {
    let mut removals = vec![];
    let mut rest = vec![];
    for legacy in &library.legacy {
        let Some(now) = stamp(&legacy.path) else {
            continue;
        };
        let record = state.get(&legacy.name);
        let current = |r: &Record| r.stamp == now && r.importer.as_deref() == Some(importer);
        if let Some(id) = &legacy.included {
            if record.is_none_or(|r| r.included.as_ref() != Some(id)) {
                rest.push(Step::Included {
                    name: legacy.name.clone(),
                    id: id.clone(),
                    stamp: now,
                });
            }
            continue;
        }
        match (&legacy.imported_as, record) {
            (Some(_), Some(r)) if current(r) => {}
            (Some(id), None) => rest.push(Step::Adopt {
                name: legacy.name.clone(),
                id: id.clone(),
                stamp: now,
            }),
            (None, Some(r)) if current(r) && r.error.is_some() => {}
            (None, Some(r)) if current(r) && state.installed_as(legacy, library).is_some() => {}
            (imported, _) => rest.push(Step::Import {
                name: legacy.name.clone(),
                path: legacy.path.clone(),
                stamp: now,
                replaces: imported.clone().or_else(|| {
                    record
                        .and_then(|r| State::owned_conversion(r, library))
                        .map(str::to_owned)
                }),
            }),
        }
    }
    for record in state.records.values() {
        let dropped = library
            .legacy
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(&record.name));
        if dropped {
            continue;
        }
        // Only what the game converted for the player, in its own import
        // folder: never a package the game ships, whatever a record says.
        if let (Some(id), Some(dir)) = (&record.id, &record.dir)
            && dir.starts_with(&format!("{IMPORT_DIR}/"))
            && library.get(id).is_some_and(|e| e.package.dir == *dir)
            && !library.shipped(id)
        {
            removals.push(Step::Remove {
                name: record.name.clone(),
                id: id.clone(),
                dir: dir.clone(),
            });
        } else {
            // Gone already, or never converted: only the record is left.
            removals.push(Step::Remove {
                name: record.name.clone(),
                id: String::new(),
                dir: String::new(),
            });
        }
    }
    removals.extend(rest);
    removals
}

/// A native Add-On zip may hold at most this many files and bytes.
const NATIVE_MAX_FILES: usize = 20_000;
const NATIVE_MAX_BYTES: u64 = 1 << 30;

/// Whether the zip at `path` is an Add-On already in this game's own format
/// (a folder at its top holding a `package.json`), not a classic Blockland
/// one for the importer. A file that cannot be read as a zip is not.
pub fn is_native_zip(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    archive.file_names().any(|n| {
        n.replace('\\', "/").split('/').count() == 2
            && (n.ends_with("/package.json") || n.ends_with("/addon.json"))
    })
}

/// Native authoring folders and ZIPs share the same installation path.
pub fn is_native(path: &Path) -> bool {
    (path.is_dir() && path.join(crate::addon::FILE).is_file()) || is_native_zip(path)
}

/// Unpack a native Add-On zip ([`is_native_zip`]) the way the importer
/// leaves a conversion: the Add-On's folder at `out`, and its host rules
/// folder (`<name>-rules`) at `<out>-rules`. Nothing is run; every path is
/// checked to stay inside the folder, and the file count and size are
/// capped. Errors leave no promise about `out`, which the caller removes.
pub fn unpack_native_zip(zip_path: &Path, out: &Path) -> Result<()> {
    let file =
        std::fs::File::open(zip_path).with_context(|| format!("Opening {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("Reading the zip")?;
    anyhow::ensure!(
        archive.len() <= NATIVE_MAX_FILES,
        "The zip holds more than {NATIVE_MAX_FILES} files"
    );
    let mut tops: BTreeMap<String, bool> = BTreeMap::new();
    let mut total = 0u64;
    let mut paths = BTreeMap::<String, usize>::new();
    let mut prefixes = BTreeMap::<String, (String, bool)>::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).context("Reading the zip")?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let parts: Vec<&str> = name.split('/').collect();
        anyhow::ensure!(
            crate::path::problem(&name).is_none()
                && paths.insert(name.to_ascii_lowercase(), i).is_none(),
            "The zip holds an unsafe path or duplicate: {name}"
        );
        anyhow::ensure!(
            !name.starts_with('/')
                && !parts[0].contains(':')
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && *p != ".." && *p != "."),
            "The zip holds an unsafe path: {name}"
        );
        anyhow::ensure!(
            parts.len() >= 2,
            "The zip holds a file outside its Add-On folders: {name}"
        );
        anyhow::ensure!(
            entry
                .unix_mode()
                .is_none_or(|mode| mode & 0o170000 != 0o120000),
            "The zip holds a linked member: {name}"
        );
        for len in 1..=parts.len() {
            let prefix = parts[..len].join("/");
            let file = len == parts.len();
            let key = prefix.to_ascii_lowercase();
            if let Some((old, old_file)) = prefixes.insert(key, (prefix.clone(), file)) {
                anyhow::ensure!(
                    old == prefix && !old_file && !file,
                    "The zip holds an aliased or file/directory path: {prefix}"
                );
            }
        }
        total = total
            .checked_add(entry.size())
            .context("Zip size overflow")?;
        anyhow::ensure!(total <= NATIVE_MAX_BYTES, "The zip is over the size limit");
        let manifest = tops.entry(parts[0].to_string()).or_default();
        *manifest |= parts.len() == 2 && matches!(parts[1], "package.json" | "addon.json");
    }
    let out = crate::path::fresh_destination(out, &[zip_path]).map_err(anyhow::Error::msg)?;
    let rules = crate::addon::rules_path(&out);
    let rules = crate::path::fresh_destination(&rules, &[zip_path]).map_err(anyhow::Error::msg)?;
    let mut copied = 0_u64;
    // Co-located authoring container: validate both manifests before staging.
    let containers: Vec<_> = tops
        .keys()
        .filter(|top| paths.contains_key(&format!("{top}/addon.json").to_ascii_lowercase()))
        .cloned()
        .collect();
    if let Some(top) = containers.first() {
        anyhow::ensure!(
            tops.len() == 1,
            "A co-located Add-On must occupy one top-level folder"
        );
        let read = |archive: &mut zip::ZipArchive<std::fs::File>,
                    name: &str,
                    limit: u64|
         -> Result<Vec<u8>> {
            let index = paths
                .get(&name.to_ascii_lowercase())
                .with_context(|| format!("Missing {name}"))?;
            let entry = archive.by_index(*index)?;
            anyhow::ensure!(entry.size() <= limit, "{name} exceeds its size limit");
            Ok(bri_files::read_bounded(entry, limit)?)
        };
        let layout =
            crate::addon::Layout::parse(&read(&mut archive, &format!("{top}/addon.json"), 4096)?)?;
        let content = read(
            &mut archive,
            &format!("{top}/{}/package.json", layout.content),
            crate::library::MAX_MANIFEST_BYTES,
        )?;
        let server = layout
            .server
            .as_ref()
            .map(|server| {
                read(
                    &mut archive,
                    &format!("{top}/{server}/package.json"),
                    crate::library::MAX_MANIFEST_BYTES,
                )
            })
            .transpose()?;
        layout.validate_manifests(&content, server.as_deref())?;
        let components = layout.components(&out);
        crate::addon::create_stages(components.iter().map(|(_, path)| path.as_path()))?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().replace('\\', "/");
            let (_, rest) = name.split_once('/').context("Missing container folder")?;
            if rest == crate::addon::FILE {
                continue;
            }
            let (component, relative) = rest
                .split_once('/')
                .context("Files must be inside a declared component")?;
            let (_, target) = components
                .iter()
                .find(|(dir, _)| *dir == component)
                .context("File in an undeclared Add-On component")?;
            let target = crate::path::inside(target, relative).map_err(anyhow::Error::msg)?;
            std::fs::create_dir_all(target.parent().context("Missing target parent")?)?;
            let mut written = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)?;
            copied += bri_files::copy_bounded(&mut entry, &mut written, NATIVE_MAX_BYTES - copied)?;
        }
        return Ok(());
    }
    let mut main = None;
    let mut rules_top = None;
    for (top, has_manifest) in &tops {
        anyhow::ensure!(*has_manifest, "{top} in the zip has no package.json");
        let slot = if top.ends_with("-rules") {
            &mut rules_top
        } else {
            &mut main
        };
        anyhow::ensure!(
            slot.replace(top.clone()).is_none(),
            "The zip holds more than one Add-On"
        );
    }
    let main = main.context("The zip holds no Add-On folder with a package.json")?;
    let has_rules = rules_top.is_some();
    crate::addon::create_stages(
        std::iter::once(out.as_path()).chain(has_rules.then_some(rules.as_path())),
    )?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("Reading the zip")?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let (top, rest) = name.split_once('/').expect("checked above");
        let base = if top == main { &out } else { &rules };
        let target = crate::path::inside(base, rest).map_err(anyhow::Error::msg)?;
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("Creating {}", dir.display()))?;
        }
        let mut written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .with_context(|| format!("Writing {}", target.display()))?;
        copied += bri_files::copy_bounded(&mut entry, &mut written, NATIVE_MAX_BYTES - copied)
            .with_context(|| format!("Writing {}", target.display()))?;
    }
    Ok(())
}

/// What [`pack_native_zip`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packed {
    /// The zip's top folders: the Add-On's, then its rules companion's.
    pub folders: Vec<String>,
    pub files: usize,
    /// Bytes of the files, before compression.
    pub bytes: u64,
    /// The zip's own SHA-256, hex.
    pub sha256: String,
    /// Paths left out: hidden files and folders, and build output.
    pub skipped: Vec<String>,
}

/// Whether a file or folder name is left out of a packaged Add-On: hidden
/// ones (`.git`, `.cargo`) and a Rust build's `target`.
fn left_out_of_zip(name: &str) -> bool {
    name.starts_with('.') || name == "target"
}

/// Write the Add-On folder `addon` (and its rules companion `<folder>-rules`
/// beside it, when there is one) as a native Add-On zip at `out`: the form
/// [`unpack_native_zip`] installs and joining players' copies are compared
/// against. The zip is the same bytes for the same files (sorted names, a
/// fixed date, no extra fields), and is read back before this returns:
/// every file must unpack to exactly the bytes on disk.
pub fn pack_native_zip(addon: &Path, out: &Path) -> Result<Packed> {
    use sha2::Digest;
    use std::io::{Read, Write};
    anyhow::ensure!(
        addon.join("package.json").is_file() || addon.join(crate::addon::FILE).is_file(),
        "{} has no package.json",
        addon.display()
    );
    let name = addon
        .file_name()
        .and_then(|n| n.to_str())
        .context("The Add-On folder needs a name")?
        .to_string();
    anyhow::ensure!(
        !name.ends_with("-rules"),
        "{name} is a rules companion; package the Add-On it belongs to"
    );
    let colocated = addon.join(crate::addon::FILE).is_file();
    if colocated {
        crate::addon::Layout::load(addon)?;
    }
    let mut folders = vec![(name.clone(), addon.to_path_buf())];
    let rules = addon.with_file_name(format!("{name}-rules"));
    if !colocated && rules.join("package.json").is_file() {
        folders.push((format!("{name}-rules"), rules));
    }
    let protected = folders
        .iter()
        .map(|(_, path)| path.as_path())
        .collect::<Vec<_>>();
    for source in &protected {
        anyhow::ensure!(
            !bri_files::is_link(&std::fs::symlink_metadata(source)?),
            "Cannot package a linked Add-On root"
        );
    }
    let out = crate::path::protected_destination(out, &protected).map_err(anyhow::Error::msg)?;
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut dirs = 0;
    for (top, dir) in &folders {
        let mut stack = vec![(dir.clone(), top.clone())];
        while let Some((dir, prefix)) = stack.pop() {
            let entries =
                std::fs::read_dir(&dir).with_context(|| format!("Reading {}", dir.display()))?;
            for entry in entries {
                let entry = entry.with_context(|| format!("Reading {}", dir.display()))?;
                let file_name = entry.file_name();
                let Some(file_name) = file_name.to_str() else {
                    anyhow::bail!(
                        "{} has a name that is not valid text",
                        entry.path().display()
                    );
                };
                let path = format!("{prefix}/{file_name}");
                if left_out_of_zip(file_name) {
                    skipped.push(path);
                    continue;
                }
                let metadata = std::fs::symlink_metadata(entry.path())?;
                let kind = metadata.file_type();
                anyhow::ensure!(
                    crate::path::problem(&path).is_none() && seen.insert(path.to_ascii_lowercase()),
                    "Non-portable or aliased Add-On path {path}"
                );
                if bri_files::is_link(&metadata) {
                    skipped.push(path);
                } else if kind.is_dir() {
                    dirs += 1;
                    anyhow::ensure!(
                        dirs <= NATIVE_MAX_FILES,
                        "The Add-On exceeds the directory budget"
                    );
                    stack.push((entry.path(), path));
                } else if kind.is_file() {
                    anyhow::ensure!(
                        files.len() < NATIVE_MAX_FILES,
                        "The Add-On exceeds the file budget"
                    );
                    files.push((path, entry.path()));
                } else {
                    // A link could point outside the Add-On.
                    skipped.push(path);
                }
            }
        }
    }
    files.sort();
    skipped.sort();
    anyhow::ensure!(
        files.len() <= NATIVE_MAX_FILES,
        "The Add-On has {} files; the game installs at most {NATIVE_MAX_FILES}",
        files.len()
    );
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("Creating {}", dir.display()))?;
    }
    // A previous partial can be a hard link, and simultaneous exports
    // must not share it. Reserve a fresh staging file without truncation.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (partial, file) = loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let partial = out.with_extension(format!("zip.partial-{}-{n}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
        {
            Ok(file) => break (partial, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("Writing {}", partial.display()));
            }
        }
    };
    struct Partial(std::path::PathBuf);
    impl Drop for Partial {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _cleanup = Partial(partial.clone());
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let mut bytes = 0u64;
    let mut sums = Vec::with_capacity(files.len());
    let mut buffer = [0u8; 65536];
    for (name, path) in &files {
        let mut file =
            std::fs::File::open(path).with_context(|| format!("Reading {}", path.display()))?;
        anyhow::ensure!(
            file.metadata()?.len() <= NATIVE_MAX_BYTES - bytes,
            "The Add-On is over the game's {} MiB install limit",
            NATIVE_MAX_BYTES >> 20
        );
        zip.start_file(name.as_str(), options)?;
        let mut digest = sha2::Sha256::new();
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            anyhow::ensure!(
                n as u64 <= NATIVE_MAX_BYTES - bytes,
                "The Add-On is over the game's {} MiB install limit",
                NATIVE_MAX_BYTES >> 20
            );
            bytes += n as u64;
            zip.write_all(&buffer[..n])?;
            digest.update(&buffer[..n]);
        }
        sums.push(digest.finalize());
    }
    zip.finish()?.sync_all()?;
    // Read it back: the game must find exactly these files, byte for byte.
    let mut archive = zip::ZipArchive::new(
        std::fs::File::open(&partial).with_context(|| format!("Reading {}", partial.display()))?,
    )
    .context("Reading back the zip")?;
    anyhow::ensure!(
        archive.len() == files.len(),
        "The zip holds {} files, not {}",
        archive.len(),
        files.len()
    );
    for ((name, _), sum) in files.iter().zip(&sums) {
        let mut entry = archive
            .by_name(name)
            .with_context(|| format!("The zip lost {name}"))?;
        let mut hasher = sha2::Sha256::new();
        std::io::copy(&mut entry, &mut hasher).with_context(|| format!("Reading back {name}"))?;
        anyhow::ensure!(
            hasher.finalize() == *sum,
            "{name} reads back different from the file on disk"
        );
    }
    drop(archive);
    anyhow::ensure!(
        is_native_zip(&partial),
        "{} is not an Add-On zip",
        partial.display()
    );
    let mut digest = sha2::Sha256::new();
    std::io::copy(&mut std::fs::File::open(&partial)?, &mut digest)?;
    let sha256 = format!("{:x}", digest.finalize());
    std::fs::rename(&partial, &out).with_context(|| format!("Writing {}", out.display()))?;
    Ok(Packed {
        folders: folders.into_iter().map(|(n, _)| n).collect(),
        files: files.len(),
        bytes,
        sha256,
        skipped,
    })
}

/// The drop folder of the content root `root`.
pub fn folder(root: &Path) -> std::path::PathBuf {
    root.join(DROP_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The pack schemas of the game these tests plan for.
    const IMPORTER: &str = "weapons 5";

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bri-classic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(DROP_DIR)).unwrap();
        dir
    }

    /// A package as the importer makes it from the dropped `name`.
    fn converted(root: &Path, name: &str) -> String {
        let id = name.to_ascii_lowercase();
        let dir = format!("{IMPORT_DIR}/{id}");
        std::fs::create_dir_all(root.join(&dir)).unwrap();
        std::fs::write(
            root.join(&dir).join("package.json"),
            json!({ "schema_version": 1, "id": id, "version": "1.0.0", "api": 1,
                "provides": [{ "kind": "weapons", "id": format!("{id}:weapons/w"), "file": "w.json" }],
                "provenance": { "source": format!("Blockland Add-On {name} (zip), sha256 00") } })
            .to_string(),
        )
        .unwrap();
        dir
    }

    fn names(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .map(|s| match s {
                Step::Import { name, replaces, .. } => format!("import {name} {replaces:?}"),
                Step::Remove { name, id, .. } => format!("remove {name} {id}"),
                Step::Adopt { name, id, .. } => format!("adopt {name} {id}"),
                Step::Included { name, id, .. } => format!("included {name} {id}"),
            })
            .collect()
    }

    #[test]
    fn a_packaged_add_on_installs_byte_for_byte_and_packs_the_same_twice() {
        let root = temp("pack");
        let gun = root.join("src/Gun");
        for (path, body) in [
            ("package.json", b"{}".as_slice()),
            ("assets/icon.png", &[0x89, b'P', b'N', b'G', 0, 255, 13, 10]),
            ("assets/deep/a.json", b"[1]"),
            (".git/HEAD", b"ref"),
            ("controller-src/target/big.o", b"obj"),
            ("controller-src/lib.rs", b"fn x() {}"),
        ] {
            let file = gun.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, body).unwrap();
        }
        std::fs::create_dir_all(root.join("src/Gun-rules")).unwrap();
        std::fs::write(root.join("src/Gun-rules/package.json"), b"{\"r\":1}").unwrap();
        let out = root.join("out/Gun.zip");
        let packed = pack_native_zip(&gun, &out).unwrap();
        assert_eq!(packed.folders, ["Gun", "Gun-rules"]);
        assert_eq!(packed.files, 5);
        assert_eq!(packed.skipped, ["Gun/.git", "Gun/controller-src/target"]);
        // Installs as the game installs a dropped zip, every byte the same.
        unpack_native_zip(&out, &root.join("installed/Gun")).unwrap();
        for (from, to) in [
            ("src/Gun/assets/icon.png", "installed/Gun/assets/icon.png"),
            (
                "src/Gun/assets/deep/a.json",
                "installed/Gun/assets/deep/a.json",
            ),
            (
                "src/Gun-rules/package.json",
                "installed/Gun-rules/package.json",
            ),
        ] {
            assert_eq!(
                std::fs::read(root.join(from)).unwrap(),
                std::fs::read(root.join(to)).unwrap()
            );
        }
        assert!(!root.join("installed/Gun/.git").exists());
        // Same files, same zip.
        let again = pack_native_zip(&gun, &root.join("out/again.zip")).unwrap();
        assert_eq!(again.sha256, packed.sha256);
        let rules = pack_native_zip(&root.join("src/Gun-rules"), &root.join("out/r.zip"));
        assert!(rules.unwrap_err().to_string().contains("rules companion"));
    }

    #[test]
    fn a_native_zip_unpacks_with_its_rules_and_refuses_unsafe_or_stray_paths() {
        use std::io::Write;
        let root = temp("native-zip");
        let zip_of = |name: &str, files: &[(&str, &str)]| {
            let path = root.join(name);
            let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for (n, body) in files {
                w.start_file(*n, zip::write::SimpleFileOptions::default())
                    .unwrap();
                w.write_all(body.as_bytes()).unwrap();
            }
            w.finish().unwrap();
            path
        };
        let good = zip_of(
            "good.zip",
            &[
                ("Gun/package.json", "{}"),
                ("Gun/sub/a.json", "1"),
                ("Gun-rules/package.json", "{}"),
            ],
        );
        assert!(is_native_zip(&good));
        let out = root.join("out/Gun");
        unpack_native_zip(&good, &out).unwrap();
        assert!(out.join("package.json").is_file() && out.join("sub/a.json").is_file());
        assert!(root.join("out/Gun-rules/package.json").is_file());
        // An existing output must never be truncated by another import.
        let existing = std::fs::read(out.join("package.json")).unwrap();
        assert!(unpack_native_zip(&good, &out).is_err());
        assert_eq!(std::fs::read(out.join("package.json")).unwrap(), existing);
        let aliased = zip_of(
            "alias.zip",
            &[
                ("Gun/package.json", "{}"),
                ("Gun/Sub/a", "1"),
                ("Gun/sub/b", "2"),
            ],
        );
        assert!(
            unpack_native_zip(&aliased, &root.join("bad/alias"))
                .unwrap_err()
                .to_string()
                .contains("aliased")
        );
        assert!(!root.join("bad/alias").exists());
        let classic = zip_of("classic.zip", &[("Weapon_Gun/description.txt", "x")]);
        assert!(!is_native_zip(&classic));
        assert!(!is_native_zip(&root.join("missing.zip")));
        for (name, files, why) in [
            (
                "up.zip",
                vec![("Gun/package.json", "{}"), ("../evil.txt", "x")],
                "unsafe",
            ),
            (
                "stray.zip",
                vec![("Gun/package.json", "{}"), ("loose.txt", "x")],
                "outside",
            ),
            (
                "two.zip",
                vec![("A/package.json", "{}"), ("B/package.json", "{}")],
                "more than one",
            ),
            ("none.zip", vec![("A/readme.txt", "x")], "no package.json"),
        ] {
            let bad = zip_of(name, &files);
            let error = format!(
                "{:#}",
                unpack_native_zip(&bad, &root.join("bad/X")).unwrap_err()
            );
            assert!(error.contains(why), "{name}: {error}");
        }
        assert!(!root.join("evil.txt").exists());
    }

    #[test]
    fn a_changed_native_zip_replaces_its_recorded_owned_package() {
        let root = temp("native-replace");
        let zip = folder(&root).join("Native.zip");
        std::fs::write(&zip, b"old").unwrap();
        let dir = "addons/native";
        std::fs::create_dir_all(root.join(dir)).unwrap();
        std::fs::write(
            root.join(dir).join("package.json"),
            json!({"id":"native","version":"1.0.0","provides":[]}).to_string(),
        )
        .unwrap();
        let mut state = State::load(&root);
        state.set(Record {
            name: "Native".into(),
            stamp: stamp(&zip).unwrap(),
            id: Some("native".into()),
            dir: Some(dir.into()),
            error: None,
            importer: Some(IMPORTER.into()),
            included: None,
        });
        assert!(plan(&Library::scan(&root).unwrap(), &state, IMPORTER).is_empty());
        std::fs::write(&zip, b"changed size").unwrap();
        assert_eq!(
            names(&plan(&Library::scan(&root).unwrap(), &state, IMPORTER)),
            ["import Native Some(\"native\")"]
        );
    }

    #[test]
    fn dropped_zips_convert_once_again_when_changed_and_go_when_removed() {
        let root = temp("plan");
        let zip = folder(&root).join("Weapon_Gun.zip");
        std::fs::write(&zip, b"PK one").unwrap();
        std::fs::write(folder(&root).join("readme.txt"), b"not an add-on").unwrap();
        let mut state = State::load(&root);
        let steps = plan(&Library::scan(&root).unwrap(), &state, IMPORTER);
        assert_eq!(names(&steps), ["import Weapon_Gun None"]);
        // Converted: nothing more to do.
        let dir = converted(&root, "Weapon_Gun");
        let Step::Import { stamp: now, .. } = steps[0] else {
            unreachable!()
        };
        state.set(Record {
            name: "Weapon_Gun".into(),
            stamp: now,
            id: Some("weapon_gun".into()),
            dir: Some(dir.clone()),
            error: None,
            included: None,
            importer: Some(IMPORTER.into()),
        });
        state.save(&root).unwrap();
        let state = State::load(&root);
        assert!(plan(&Library::scan(&root).unwrap(), &state, IMPORTER).is_empty());
        // A new copy is converted again, replacing the old conversion.
        std::fs::write(&zip, b"PK two, longer").unwrap();
        assert_eq!(
            names(&plan(&Library::scan(&root).unwrap(), &state, IMPORTER)),
            ["import Weapon_Gun Some(\"weapon_gun\")"]
        );
        // Taken out of the folder, its conversion goes.
        std::fs::remove_file(&zip).unwrap();
        assert_eq!(
            names(&plan(&Library::scan(&root).unwrap(), &state, IMPORTER)),
            ["remove Weapon_Gun weapon_gun"]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A zip left as it was, converted by an older game (whose packs this
    /// one cannot read), is converted again in place of that conversion; a
    /// failure is tried again too, as this game's importer may manage it.
    #[test]
    fn an_older_importers_conversion_is_made_again() {
        let root = temp("older");
        let zip = folder(&root).join("Weapon_Gun.zip");
        std::fs::write(&zip, b"PK one").unwrap();
        let dir = converted(&root, "Weapon_Gun");
        let mut state = State::load(&root);
        let record = Record {
            name: "Weapon_Gun".into(),
            stamp: stamp(&zip).unwrap(),
            id: Some("weapon_gun".into()),
            dir: Some(dir),
            error: None,
            included: None,
            importer: Some("weapons 4".into()),
        };
        state.set(record.clone());
        let library = Library::scan(&root).unwrap();
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["import Weapon_Gun Some(\"weapon_gun\")"]
        );
        // One from before the game recorded its importer, likewise.
        state.set(Record {
            importer: None,
            ..record.clone()
        });
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["import Weapon_Gun Some(\"weapon_gun\")"]
        );
        // Converted by this one: nothing to do.
        state.set(Record {
            importer: Some(IMPORTER.into()),
            ..record.clone()
        });
        assert!(plan(&library, &state, IMPORTER).is_empty());
        // A zip the older importer could not convert is tried again.
        let bad = folder(&root).join("Broken.zip");
        std::fs::write(&bad, b"PK").unwrap();
        let failed = Record {
            name: "Broken".into(),
            stamp: stamp(&bad).unwrap(),
            id: None,
            dir: None,
            error: Some("unreadable".into()),
            included: None,
            importer: Some("weapons 4".into()),
        };
        state.set(failed.clone());
        let library = Library::scan(&root).unwrap();
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["import Broken None"]
        );
        state.set(Record {
            importer: Some(IMPORTER.into()),
            ..failed
        });
        assert!(plan(&library, &state, IMPORTER).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failures_wait_for_a_change_and_older_conversions_are_adopted() {
        let root = temp("failures");
        let bad = folder(&root).join("Broken.zip");
        std::fs::write(&bad, b"not a zip").unwrap();
        std::fs::write(folder(&root).join("Weapon_Old.zip"), b"PK").unwrap();
        converted(&root, "Weapon_Old");
        let mut state = State::load(&root);
        let library = Library::scan(&root).unwrap();
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["import Broken None", "adopt Weapon_Old weapon_old"]
        );
        state.set(Record {
            name: "Broken".into(),
            stamp: stamp(&bad).unwrap(),
            id: None,
            dir: None,
            error: Some("not a zip".into()),
            included: None,
            importer: Some(IMPORTER.into()),
        });
        let broken = library.legacy.iter().find(|l| l.name == "Broken").unwrap();
        assert_eq!(state.failed(broken), Some("not a zip"));
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["adopt Weapon_Old weapon_old"]
        );
        std::fs::write(&bad, b"PK fixed and longer").unwrap();
        assert_eq!(state.failed(broken), None);
        assert_eq!(
            names(&plan(&library, &state, IMPORTER)),
            ["import Broken None", "adopt Weapon_Old weapon_old"]
        );
        // Removed after failing: only its record goes.
        std::fs::remove_file(&bad).unwrap();
        assert_eq!(
            names(&plan(&Library::scan(&root).unwrap(), &state, IMPORTER)),
            ["remove Broken ", "adopt Weapon_Old weapon_old"]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dropped_folders_stamp_follows_its_files() {
        let root = temp("stamp");
        let dir = folder(&root).join("Brick_Mine");
        std::fs::create_dir_all(dir.join("icons")).unwrap();
        std::fs::write(dir.join("server.cs"), b"// one").unwrap();
        let before = stamp(&dir).unwrap();
        std::fs::write(dir.join("icons/a.png"), b"png").unwrap();
        let after = stamp(&dir).unwrap();
        assert_eq!((before.files, after.files), (1, 2));
        assert_ne!(before, after);
        assert!(stamp(&root.join("missing")).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_or_unreadable_state_is_empty() {
        let root = temp("state");
        assert!(State::load(&root).records.is_empty());
        std::fs::write(root.join(STATE_FILE), b"{ nonsense").unwrap();
        assert!(State::load(&root).records.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uninstalling_a_conversion_turns_it_off_and_deletes_only_imports() {
        let root = temp("uninstall");
        let dir = converted(&root, "Weapon_Gun");
        // A port's host rules beside it, needing it.
        let rules = format!("{dir}-rules");
        std::fs::create_dir_all(root.join(&rules)).unwrap();
        std::fs::write(
            root.join(&rules).join("package.json"),
            json!({ "schema_version": 1, "id": "weapon_gun-rules", "version": "1.0.0", "api": 1,
                "dependencies": { "weapon_gun": "^1.0" },
                "provides": [{ "kind": "behaviour", "id": "weapon_gun-rules:behaviour/b", "file": "b.json" }] })
            .to_string(),
        )
        .unwrap();
        let mut library = Library::scan(&root).unwrap();
        let plan = library.plan("weapon_gun-rules", true);
        library.apply(&plan).unwrap();
        assert!(library.get("weapon_gun").unwrap().enabled);
        library.uninstall("weapon_gun").unwrap();
        assert!(library.get("weapon_gun").is_none() && library.get("weapon_gun-rules").is_none());
        assert!(!root.join(&dir).exists() && !root.join(&rules).exists());
        // A package the game did not convert stays.
        std::fs::create_dir_all(root.join("mods/mine")).unwrap();
        std::fs::write(
            root.join("mods/mine/package.json"),
            json!({ "schema_version": 1, "id": "mine", "version": "1.0.0", "api": 1,
                "provides": [{ "kind": "weapons", "id": "mine:weapons/w", "file": "w.json" }] })
            .to_string(),
        )
        .unwrap();
        let mut library = Library::scan(&root).unwrap();
        assert!(library.uninstall("mine").is_err());
        assert!(root.join("mods/mine").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }
}
