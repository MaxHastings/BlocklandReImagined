//! Read-only view of a v20 installation: loose files plus Add-On ZIP members
//! addressed as `Add-Ons/<zip base name>/<member>`, like Torque's resource
//! manager. Lookups are case-insensitive (the install comes from Windows).

use anyhow::{Context, Result, ensure};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VISIBLE_ENTRIES: usize = 65_536;
// Same compressed archive allowance as the legacy Add-On ingest path.
const MAX_ARCHIVE_BYTES: u64 = (256 + 16) * 1024 * 1024;

/// The same portable path policy used by package readers and writers.
pub(crate) fn safe_relative(path: &str) -> bool {
    bri_package::path::problem(path).is_none()
}

#[derive(Debug, Clone)]
enum Origin {
    Loose,
    Zip { archive: PathBuf, member: String },
}

pub struct Vfs {
    root: PathBuf,
    /// lower-case virtual path -> (original-case virtual path, origin)
    entries: BTreeMap<String, (String, Origin)>,
    pub warnings: Vec<String>,
    reads: RefCell<BTreeMap<String, serde_json::Value>>,
}

impl Vfs {
    pub fn open(root: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let mut vfs = Vfs {
            root: root.clone(),
            entries: BTreeMap::new(),
            warnings: Vec::new(),
            reads: RefCell::new(BTreeMap::new()),
        };
        vfs.walk(&root)?;
        Ok(vfs)
    }

    /// Sorted depth-first traversal without unbounded recursion. Count entries
    /// while enumerating, before retaining their directory metadata.
    fn walk(&mut self, root: &Path) -> Result<()> {
        let mut pending = vec![root.to_path_buf()];
        let mut count = 0usize;
        while let Some(path) = pending.pop() {
            let meta = fs::symlink_metadata(&path)?;
            if bri_files::is_link(&meta) {
                self.warnings
                    .push(format!("{}: linked source skipped", path.display()));
                continue;
            }
            if meta.is_dir() {
                let mut children = Vec::new();
                for entry in
                    fs::read_dir(&path).with_context(|| format!("reading {}", path.display()))?
                {
                    count += 1;
                    ensure!(
                        count <= MAX_VISIBLE_ENTRIES,
                        "UI source tree entry budget exceeded"
                    );
                    children.push(entry?.path());
                }
                children.sort();
                pending.extend(children.into_iter().rev());
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let rel = path
                .strip_prefix(root)?
                .to_str()
                .context("invalid source filename")?
                .replace('\\', "/");
            if !safe_relative(&rel) {
                self.warnings
                    .push(format!("{rel}: unsafe source path; skipped"));
                continue;
            }
            let is_addon_zip = rel.to_ascii_lowercase().starts_with("add-ons/")
                && rel.to_ascii_lowercase().ends_with(".zip")
                && rel.matches('/').count() == 1;
            if is_addon_zip {
                self.index_zip(&path, &rel)?;
            }
            let key = rel.to_ascii_lowercase();
            // Loose resources supersede archived resources, not another
            // case-aliased loose file. Report unsupported aliases explicitly.
            if let Some((previous, Origin::Loose)) = self.entries.get(&key) {
                self.warnings.push(format!(
                    "{rel}: ambiguous loose alias of {previous}; keeping first"
                ));
            } else {
                self.entries.insert(key, (rel, Origin::Loose));
            }
            ensure!(
                self.entries.len() <= MAX_VISIBLE_ENTRIES,
                "UI virtual index entry budget exceeded"
            );
        }
        Ok(())
    }

    fn index_zip(&mut self, archive: &Path, rel: &str) -> Result<()> {
        let base = &rel[..rel.len() - 4];
        let file = match fs::File::open(archive) {
            Ok(f) => f,
            Err(e) => {
                self.warnings.push(format!("{rel}: {e}"));
                return Ok(());
            }
        };
        if file.metadata()?.len() > MAX_ARCHIVE_BYTES {
            self.warnings
                .push(format!("{rel}: oversized archive; skipped"));
            return Ok(());
        }
        let mut zip = match zip::ZipArchive::new(file) {
            Ok(z) => z,
            Err(e) => {
                self.warnings
                    .push(format!("{rel}: not a readable ZIP ({e}); skipped"));
                return Ok(());
            }
        };
        if zip.len() > MAX_VISIBLE_ENTRIES {
            self.warnings.push(format!(
                "{rel}: archive index entry budget exceeded; skipped"
            ));
            return Ok(());
        }
        for i in 0..zip.len() {
            let f = match zip.by_index_raw(i) {
                Ok(f) => f,
                Err(e) => {
                    self.warnings
                        .push(format!("{rel}: unreadable member {i}: {e}"));
                    continue;
                }
            };
            if f.is_dir() {
                continue;
            }
            // Virtual path normalization never changes the literal name used
            // when reopening an archive member.
            let member = f.name().to_owned();
            let normalized = member.replace('\\', "/");
            let virt = format!("{base}/{normalized}");
            if !safe_relative(&normalized) || !safe_relative(&virt) || f.size() > MAX_ASSET_BYTES {
                self.warnings.push(format!(
                    "{rel}:{member}: unsafe path or oversized member; skipped"
                ));
                continue;
            }
            let key = virt.to_ascii_lowercase();
            match self.entries.entry(key) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert((
                        virt,
                        Origin::Zip {
                            archive: archive.to_path_buf(),
                            member,
                        },
                    ));
                }
                std::collections::btree_map::Entry::Occupied(entry) => {
                    if matches!(&entry.get().1, Origin::Zip { .. }) {
                        self.warnings.push(format!(
                            "{rel}:{member}: ambiguous virtual member; keeping {}",
                            entry.get().0
                        ));
                    }
                }
            }
            ensure!(
                self.entries.len() <= MAX_VISIBLE_ENTRIES,
                "UI virtual index entry budget exceeded"
            );
        }
        Ok(())
    }

    /// Original-case virtual path for a (case-insensitive) path, if present.
    pub fn resolve(&self, path: &str) -> Option<&str> {
        self.entries
            .get(&path.replace('\\', "/").to_ascii_lowercase())
            .map(|(p, _)| p.as_str())
    }

    /// Try `path` with each extension in order (`""` = as given).
    pub fn resolve_with_ext(&self, path: &str, exts: &[&str]) -> Option<String> {
        exts.iter()
            .find_map(|e| self.resolve(&format!("{path}{e}")).map(str::to_string))
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        let (actual, origin) = self
            .entries
            .get(&path.replace('\\', "/").to_ascii_lowercase())
            .with_context(|| format!("{path} not found in install"))?;
        let bytes = match origin {
            Origin::Loose => {
                let p =
                    bri_package::path::inside(&self.root, actual).map_err(anyhow::Error::msg)?;
                bri_files::read_file_bounded(&p, MAX_ASSET_BYTES)?
            }
            Origin::Zip { archive, member } => {
                let rel = archive
                    .strip_prefix(&self.root)?
                    .to_str()
                    .context("invalid archive path")?
                    .replace('\\', "/");
                let path =
                    bri_package::path::inside(&self.root, &rel).map_err(anyhow::Error::msg)?;
                let file = fs::File::open(path)?;
                ensure!(
                    file.metadata()?.is_file() && file.metadata()?.len() <= MAX_ARCHIVE_BYTES,
                    "unsafe or oversized archive"
                );
                let mut zip = zip::ZipArchive::new(file)?;
                ensure!(
                    zip.len() <= MAX_VISIBLE_ENTRIES,
                    "archive index entry budget exceeded"
                );
                let f = zip.by_name(member)?;
                ensure!(
                    f.size() <= MAX_ASSET_BYTES,
                    "oversized archive source {actual}"
                );
                bri_files::read_bounded(f, MAX_ASSET_BYTES)?
            }
        };
        self.reads.borrow_mut().insert(
            actual.clone(),
            serde_json::json!({
                "virtual_path": actual, "source": self.describe(actual),
                "sha256": crate::sha(&bytes), "bytes": bytes.len()
            }),
        );
        Ok(bytes)
    }

    pub fn source_records(&self) -> Vec<serde_json::Value> {
        self.reads.borrow().values().cloned().collect()
    }

    /// Human-readable origin for provenance.
    pub fn describe(&self, path: &str) -> String {
        match self
            .entries
            .get(&path.replace('\\', "/").to_ascii_lowercase())
        {
            Some((p, Origin::Loose)) => p.clone(),
            Some((_, Origin::Zip { archive, member })) => format!(
                "{}:{}",
                archive
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                member
            ),
            None => path.to_string(),
        }
    }

    /// All virtual paths (original case) under `prefix` (case-insensitive).
    pub fn list(&self, prefix: &str) -> Vec<String> {
        let low = prefix.to_ascii_lowercase();
        self.entries
            .range(low.clone()..)
            .take_while(|(k, _)| k.starts_with(&low))
            .map(|(_, (p, _))| p.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn preserves_literal_zip_name_and_unique_virtual_selection() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "bri-ui-vfs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _temp = Temp(root.clone());
        let addons = root.join("Add-Ons");
        fs::create_dir_all(&addons)?;
        let mut zip = zip::ZipWriter::new(fs::File::create(addons.join("Test.zip"))?);
        for (name, bytes) in [
            ("folder\\tone.png", b"first".as_slice()),
            ("folder/tone.png", b"alias".as_slice()),
            ("../escape.png", b"bad".as_slice()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
        let vfs = Vfs::open(&root)?;
        assert_eq!(vfs.read("ADD-ONS/test/FOLDER/tone.png")?, b"first");
        assert_eq!(
            vfs.source_records()[0]["source"],
            "Test.zip:folder\\tone.png"
        );
        assert!(vfs.resolve("Add-Ons/Test/../escape.png").is_none());
        assert!(
            vfs.warnings
                .iter()
                .any(|w| w.contains("ambiguous virtual member"))
        );
        let loose = addons.join("Test/folder");
        fs::create_dir_all(&loose)?;
        fs::write(loose.join("tone.png"), b"loose")?;
        let big = fs::File::create(loose.join("big.png"))?;
        big.set_len(MAX_ASSET_BYTES + 1)?;
        drop(big);
        let vfs = Vfs::open(&root)?;
        assert_eq!(vfs.read("Add-Ons/Test/folder/tone.png")?, b"loose");
        assert!(vfs.read("Add-Ons/Test/folder/big.png").is_err());
        Ok(())
    }
}
