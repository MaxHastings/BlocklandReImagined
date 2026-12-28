//! Read-only virtual file system over a Blockland installation: loose files
//! plus `Add-Ons/<Name>.zip` members mounted at `Add-Ons/<Name>/...`, with
//! Windows-style case-insensitive lookup. Nothing is ever written back.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek};

const MAX_MEMBER_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 65536;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Container {
    Loose(PathBuf),
    Zip {
        archive: String,
        member: String,
        index: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Entry {
    /// Virtual path with original case, `/` separators.
    pub path: String,
    pub container: Container,
    /// `base`, the add-on directory name, or `root` for top-level files.
    pub package: String,
    pub size: u64,
}

impl Entry {
    pub fn container_label(&self) -> String {
        match &self.container {
            Container::Loose(_) => "loose".into(),
            Container::Zip { archive, .. } => format!("zip:{archive}"),
        }
    }
    /// Evidence label: `Add-Ons/X.zip!member` or the virtual path.
    pub fn evidence_label(&self) -> String {
        match &self.container {
            Container::Loose(_) => self.path.clone(),
            Container::Zip {
                archive, member, ..
            } => format!("{archive}!{member}"),
        }
    }
    pub fn extension(&self) -> String {
        self.path
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    }
}

#[derive(Debug, Clone)]
pub struct Archive {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    pub members: usize,
}

pub struct Vfs {
    root: PathBuf,
    /// lower-case virtual path -> entry
    entries: BTreeMap<String, Entry>,
    pub archives: Vec<Archive>,
    /// Problems encountered while indexing (unreadable archives, duplicates).
    pub problems: Vec<String>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn package_of(path: &str) -> String {
    let mut parts = path.split('/');
    match parts.next() {
        Some(top) if top.eq_ignore_ascii_case("base") => "base".into(),
        Some(top) if top.eq_ignore_ascii_case("Add-Ons") => {
            parts.next().unwrap_or("Add-Ons").to_string()
        }
        _ => "root".into(),
    }
}

impl Vfs {
    /// Index `base/` and `Add-Ons/` (loose files and zip members).
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("{}: {e}", root.display()))?;
        if !bri_package::path::inside(&root, "base")?.is_dir() {
            return Err(format!(
                "{} does not look like a Blockland installation (no base/)",
                root.display()
            ));
        }
        let mut vfs = Vfs {
            root: root.clone(),
            entries: BTreeMap::new(),
            archives: Vec::new(),
            problems: Vec::new(),
        };
        let mut loose = Vec::new();
        for top in ["base", "Add-Ons"] {
            let dir = bri_package::path::inside(&root, top)?;
            if dir.is_dir() {
                walk(&dir, &mut loose)
                    .map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
            }
        }
        // Top-level executable is indexed for engine-string evidence only.
        for f in ["blocklandv20.exe", "Blockland.exe"] {
            let p = bri_package::path::inside(&root, f)?;
            if p.is_file() {
                loose.push(p);
            }
        }
        loose.sort();
        for p in loose {
            let rel = p
                .strip_prefix(&root)
                .map_err(|_| format!("source escaped root: {}", p.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            if let Some(problem) = bri_package::path::problem(&rel) {
                vfs.problems
                    .push(format!("unsafe source path {rel}: {problem}"));
                continue;
            }
            let size = fs::metadata(&p)
                .map_err(|e| format!("{}: {e}", p.display()))?
                .len();
            let is_addon_zip = rel.to_ascii_lowercase().starts_with("add-ons/")
                && rel.to_ascii_lowercase().ends_with(".zip")
                && rel.matches('/').count() == 1;
            if is_addon_zip {
                vfs.index_zip(&p, &rel);
                continue;
            }
            vfs.insert(Entry {
                package: package_of(&rel),
                path: rel,
                container: Container::Loose(p),
                size,
            });
        }
        Ok(vfs)
    }

    fn insert(&mut self, e: Entry) {
        let key = e.path.to_ascii_lowercase();
        if let Some(prev) = self.entries.get(&key) {
            // Loose files shadow archive members in Torque's resource manager.
            let prev_loose = matches!(prev.container, Container::Loose(_));
            let new_loose = matches!(e.container, Container::Loose(_));
            self.problems.push(format!(
                "duplicate virtual path {} ({} vs {})",
                e.path,
                prev.container_label(),
                e.container_label()
            ));
            if prev_loose || !new_loose {
                return;
            }
        }
        self.entries.insert(key, e);
    }

    fn index_zip(&mut self, path: &Path, rel: &str) {
        let indexed = (|| -> Result<_, std::io::Error> {
            // Hash the archive in bounded chunks, then parse the central
            // directory without retaining a second full compressed copy.
            let mut file = fs::File::open(path)?;
            let mut digest = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let n = file.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                digest.update(&buffer[..n]);
            }
            let size = file.metadata()?.len();
            file.rewind()?;
            Ok((file, format!("{:x}", digest.finalize()), size))
        })();
        let (file, sha, archive_bytes) = match indexed {
            Ok(v) => v,
            Err(e) => {
                self.problems.push(format!("cannot read {rel}: {e}"));
                return;
            }
        };
        let base = rel.rsplit('/').next().unwrap_or(rel);
        let stem = base[..base.len() - 4].to_string(); // .zip is case-insensitive
        let mut zip = match zip::ZipArchive::new(file) {
            Ok(z) => z,
            Err(e) => {
                self.problems
                    .push(format!("cannot open archive {rel}: {e}"));
                return;
            }
        };
        if zip.len() > MAX_ARCHIVE_ENTRIES {
            self.problems
                .push(format!("{rel}: archive entry budget exceeded"));
            return;
        }
        let mut members = 0;
        for i in 0..zip.len() {
            let Ok(f) = zip.by_index(i) else {
                self.problems
                    .push(format!("unreadable member {i} in {rel}"));
                continue;
            };
            if f.is_dir() {
                continue;
            }
            // Keep the literal archive identity separate from the
            // Windows-style normalized lookup key. Duplicate members also
            // retain the exact selected entry index.
            let member = f.name().to_string();
            let normalized = member.replace('\\', "/");
            let vpath = format!("Add-Ons/{stem}/{normalized}");
            members += 1;
            let size = f.size();
            if bri_package::path::problem(&normalized).is_some() || size > MAX_MEMBER_BYTES {
                self.problems
                    .push(format!("{rel}!{member}: unsafe or oversized member"));
                continue;
            }
            drop(f);
            self.insert(Entry {
                path: vpath,
                container: Container::Zip {
                    archive: rel.to_string(),
                    member,
                    index: i,
                },
                package: stem.clone(),
                size,
            });
        }
        self.archives.push(Archive {
            path: rel.to_string(),
            sha256: sha,
            bytes: archive_bytes,
            members,
        });
    }

    pub fn get(&self, virtual_path: &str) -> Option<&Entry> {
        self.entries
            .get(&virtual_path.replace('\\', "/").to_ascii_lowercase())
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    pub fn read(&self, e: &Entry) -> Result<Vec<u8>, String> {
        match &e.container {
            Container::Loose(_) => {
                let path = bri_package::path::inside(&self.root, &e.path)?;
                bri_files::read_file_bounded(&path, MAX_MEMBER_BYTES)
                    .map_err(|err| format!("{}: {err}", path.display()))
            }
            Container::Zip {
                archive,
                member,
                index,
            } => {
                let path = bri_package::path::inside(&self.root, archive)?;
                let file = fs::File::open(path).map_err(|err| format!("{archive}: {err}"))?;
                let mut z =
                    zip::ZipArchive::new(file).map_err(|err| format!("{archive}: {err}"))?;
                if z.len() > MAX_ARCHIVE_ENTRIES {
                    return Err(format!("{archive}: archive entry budget exceeded"));
                }
                let f = z
                    .by_index(*index)
                    .map_err(|err| format!("{archive}!{member}: {err}"))?;
                if f.name() != member || f.is_dir() || f.size() > MAX_MEMBER_BYTES {
                    return Err(format!(
                        "{archive}!{member}: changed or oversized source member"
                    ));
                }
                bri_files::read_bounded(f, MAX_MEMBER_BYTES)
                    .map_err(|err| format!("{archive}!{member}: {err}"))
            }
        }
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        if bri_files::is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            walk(&entry.path(), out)?;
        } else if meta.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

/// Normalise a Torque path reference relative to the script that contains it.
/// `~/x` -> `<script's top directory>/x`, `./x` -> `<script dir>/x`.
pub fn resolve_script_path(script_virtual_path: &str, raw: &str) -> String {
    let raw = raw.trim().replace('\\', "/");
    let script_dir = script_virtual_path
        .rsplit_once('/')
        .map(|(d, _)| d)
        .unwrap_or("");
    let joined = if let Some(rest) = raw.strip_prefix("~/") {
        let top = script_virtual_path.split('/').next().unwrap_or("");
        format!("{top}/{rest}")
    } else if raw.starts_with("./") || raw.starts_with("../") {
        format!("{script_dir}/{raw}")
    } else {
        raw.clone()
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in joined.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::resolve_script_path as r;

    #[test]
    fn zip_lookup_retains_literal_member_and_selected_index() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("bri-audio-vfs-{}", std::process::id()));
        std::fs::create_dir_all(root.join("base")).unwrap();
        std::fs::create_dir_all(root.join("Add-Ons")).unwrap();
        let file = std::fs::File::create(root.join("Add-Ons/Audio_Test.ZiP")).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("audio\\tone.wav", options).unwrap();
        zip.write_all(b"first").unwrap();
        zip.start_file("audio/tone.wav", options).unwrap();
        zip.write_all(b"second").unwrap();
        zip.start_file("../unsafe.wav", options).unwrap();
        zip.write_all(b"unsafe").unwrap();
        zip.finish().unwrap();
        let vfs = super::Vfs::open(&root).unwrap();
        let entry = vfs.get("Add-Ons/Audio_Test/audio/tone.wav").unwrap();
        assert_eq!(vfs.read(entry).unwrap(), b"first");
        assert!(
            vfs.problems
                .iter()
                .any(|p| p.contains("duplicate virtual path"))
        );
        assert!(vfs.get("Add-Ons/Audio_Test/../unsafe.wav").is_none());
        assert!(
            vfs.problems
                .iter()
                .any(|p| p.contains("unsafe or oversized member"))
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn torque_path_forms() {
        assert_eq!(
            r(
                "base/client/scripts/allClientScripts-Vanilla.cs",
                "~/data/sound/error.wav"
            ),
            "base/data/sound/error.wav"
        );
        assert_eq!(
            r("Add-Ons/Weapon_Gun/server.cs", "./gunShot1.wav"),
            "Add-Ons/Weapon_Gun/gunShot1.wav"
        );
        assert_eq!(r("Add-Ons/X/a/b.cs", "../y.wav"), "Add-Ons/X/y.wav");
        assert_eq!(
            r(
                "Add-Ons/Sound_Synth4/server.cs",
                "base/data/sound/notes/Synth 4/Synth4_00.wav"
            ),
            "base/data/sound/notes/Synth 4/Synth4_00.wav"
        );
    }
}
