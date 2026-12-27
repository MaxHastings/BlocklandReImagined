//! Reads one Add-On (a zip or a folder) into virtual paths
//! `Add-Ons/<Name>/<member>`, the way Blockland mounts it. Bounded, read-only.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Seek},
    path::Path,
};

pub const MAX_MEMBERS: usize = 4096;
pub const MAX_MEMBER_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
// Allow archive headers and compressed-stream overhead without holding a second
// entire compressed archive in memory while expanding its members.
const MAX_ARCHIVE_BYTES: u64 = MAX_TOTAL_BYTES as u64 + (16 << 20);

fn archive_file(path: &Path) -> Result<(std::fs::File, String)> {
    let mut file = std::fs::File::open(path)?;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= MAX_ARCHIVE_BYTES,
        "Archive exceeds input byte budget"
    );
    let mut digest = Sha256::new();
    let mut count = 0u64;
    let mut block = [0u8; 65536];
    loop {
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(
            count <= MAX_ARCHIVE_BYTES,
            "Archive exceeds input byte budget"
        );
        digest.update(&block[..n]);
    }
    file.rewind()?;
    Ok((file, format!("{:x}", digest.finalize())))
}

fn remaining(total: usize, size: u64) -> Result<u64> {
    ensure!(size <= MAX_MEMBER_BYTES, "Oversized member");
    let budget = MAX_TOTAL_BYTES
        .checked_sub(total)
        .context("Aggregate byte budget exceeded")? as u64;
    ensure!(size <= budget, "Aggregate byte budget exceeded");
    Ok(budget.min(MAX_MEMBER_BYTES))
}

#[derive(Debug, Clone)]
pub struct File {
    /// Virtual path with the source's spelling.
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    pub origin: String,
    pub format: &'static str,
    pub sha256: String,
    /// Keyed by lower-case virtual path; Torque resolves paths case-insensitively.
    pub files: BTreeMap<String, File>,
    /// Members refused while reading, with why.
    pub refused: Vec<(String, String)>,
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Source {
    pub fn dir(&self) -> String {
        format!("Add-Ons/{}", self.name)
    }
    pub fn get(&self, virtual_path: &str) -> Option<&File> {
        self.files.get(&virtual_path.to_ascii_lowercase())
    }
    /// The member name inside the Add-On (`shotgun.dts`).
    pub fn member<'a>(&self, file: &'a File) -> &'a str {
        &file.path[self.dir().len() + 1..]
    }
}

fn safe(member: &str) -> Result<String, String> {
    let m = member.replace('\\', "/");
    if m.starts_with('/') || m.contains(':') || m.split('/').any(|p| p == "..") {
        return Err("path escapes the Add-On".into());
    }
    let normalized = m
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/");
    if normalized.is_empty() {
        return Err("empty member".into());
    }
    Ok(normalized)
}

pub fn read(path: &Path) -> Result<Source> {
    let meta = std::fs::metadata(path)?;
    ensure!(
        meta.is_dir() || meta.is_file(),
        "Add-On path is not a regular file or folder"
    );
    let directory = meta.is_dir();
    let name = if directory {
        path.file_name()
    } else {
        path.file_stem()
    }
    .and_then(|s| s.to_str())
    .context("Add-On path has no name")?
    .to_owned();
    let mut members: Vec<(String, Vec<u8>)> = vec![];
    let mut refused = vec![];
    let mut total = 0usize;
    let (format, sha256) = if directory {
        let mut count = 0usize;
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)? {
                let entry = entry?;
                count += 1;
                ensure!(count <= MAX_MEMBERS, "Member budget exceeded");
                let meta = std::fs::symlink_metadata(entry.path())?;
                if bri_files::is_link(&meta) {
                    refused.push((entry.path().display().to_string(), "symlink".into()));
                } else if meta.is_dir() {
                    stack.push(entry.path());
                } else if meta.is_file() {
                    let rel = entry
                        .path()
                        .strip_prefix(path)?
                        .to_string_lossy()
                        .replace('\\', "/");
                    let limit = remaining(total, meta.len()).with_context(|| rel.clone())?;
                    let bytes = bri_files::read_file_bounded(&entry.path(), limit)
                        .with_context(|| format!("Reading member {rel}"))?;
                    total += bytes.len();
                    members.push((rel, bytes));
                } else {
                    refused.push((
                        entry.path().display().to_string(),
                        "not a regular file".into(),
                    ));
                }
            }
        }
        members.sort();
        let mut h = Sha256::new();
        for (m, b) in &members {
            h.update(m.as_bytes());
            h.update(hash(b).as_bytes());
        }
        ("folder", format!("{:x}", h.finalize()))
    } else if bri_convert::archive::is_rar(path)? {
        // Some community ".zip" files are RAR archives; read through 7z.
        let (_, digest) = archive_file(path)?;
        for (member, data) in bri_convert::archive::rar_assets(path)? {
            remaining(total, data.len() as u64)?;
            total += data.len();
            members.push((member, data));
        }
        ensure!(members.len() <= MAX_MEMBERS, "Member budget exceeded");
        ("rar", digest)
    } else {
        let (file, digest) =
            archive_file(path).with_context(|| format!("reading {}", path.display()))?;
        let mut zip = zip::ZipArchive::new(file).context("not a zip archive")?;
        ensure!(zip.len() <= MAX_MEMBERS, "Member budget exceeded");
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let member = entry.name().to_owned();
            if entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                refused.push((member, "symlink".into()));
                continue;
            }
            let limit = remaining(total, entry.size()).with_context(|| member.clone())?;
            let data = bri_files::read_bounded(&mut entry, limit)
                .with_context(|| format!("Reading member {member}"))?;
            total += data.len();
            members.push((member, data));
        }
        ("zip", digest)
    };
    ensure!(total <= MAX_TOTAL_BYTES, "Aggregate byte budget exceeded");
    // Normalize virtual spelling before detecting an archive wrapper or
    // duplicate. The hash above still records the original source identity.
    let members: Vec<_> = members
        .into_iter()
        .filter_map(|(member, bytes)| match safe(&member) {
            Ok(name) => Some((name, bytes)),
            Err(why) => {
                refused.push((member, why));
                None
            }
        })
        .collect();
    // Some zips wrap everything in one folder named after the Add-On.
    let wrapper = format!("{}/", name.to_ascii_lowercase());
    let wrapped = !members.is_empty()
        && members
            .iter()
            .all(|(m, _)| m.to_ascii_lowercase().starts_with(&wrapper));
    let mut files = BTreeMap::new();
    for (member, bytes) in members {
        let member = if wrapped {
            member[wrapper.len()..].to_owned()
        } else {
            member
        };
        let path = format!("Add-Ons/{name}/{member}");
        // Keep the first accepted identity. Never silently replace
        // a previously reviewed case-insensitive virtual path.
        match files.entry(path.to_ascii_lowercase()) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(File { path, bytes });
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                refused.push((path, "duplicate normalized virtual path".into()));
            }
        }
    }

    Ok(Source {
        name,
        origin: path.display().to_string(),
        format,
        sha256,
        files,
        refused,
    })
}

/// Resolves a script path the way Torque does relative to `script`:
/// `./x` is the script's folder, `~/x` is `base/x`, otherwise root-relative.
pub fn resolve(script: &str, value: &str) -> String {
    let v = value.trim().replace('\\', "/");
    if let Some(rest) = v.strip_prefix("./") {
        let dir = script.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{dir}/{rest}")
    } else if let Some(rest) = v.strip_prefix("~/") {
        format!("base/{rest}")
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budgets_apply_before_decoding_next_member() {
        assert_eq!(remaining(MAX_TOTAL_BYTES - 5, 5).unwrap(), 5);
        assert!(remaining(MAX_TOTAL_BYTES - 5, 6).is_err());
        assert!(remaining(0, MAX_MEMBER_BYTES + 1).is_err());
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Addon.v2");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("data.txt"), b"payload").unwrap();
        let imported = read(&folder).unwrap();
        assert_eq!(imported.name, "Addon.v2");
        assert_eq!(
            imported.get("Add-Ons/Addon.v2/data.txt").unwrap().bytes,
            b"payload"
        );
    }

    #[test]
    fn zip_aliases_do_not_overwrite_the_first_virtual_member() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Alias.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (member, data) in [
            ("./Alias/data.txt", b"first".as_slice()),
            ("alias/DATA.txt", b"second".as_slice()),
        ] {
            zip.start_file(member, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        let src = read(&path).unwrap();
        assert_eq!(src.files.len(), 1);
        assert_eq!(src.get("Add-Ons/Alias/data.txt").unwrap().bytes, b"first");
        assert_eq!(src.refused.len(), 1);
        assert_eq!(src.sha256, hash(&std::fs::read(&path).unwrap()));
    }

    #[test]
    fn torque_paths() {
        assert_eq!(resolve("Add-Ons/A/b/c.cs", "./x.dts"), "Add-Ons/A/b/x.dts");
        assert_eq!(resolve("Add-Ons/A/c.cs", "~/data/x"), "base/data/x");
        assert_eq!(
            resolve("Add-Ons/A/c.cs", "Add-ons/B/y.blb"),
            "Add-ons/B/y.blb"
        );
        assert!(safe("../x").is_err() && safe("a/b").is_ok());
        assert_eq!(safe("./a//b").unwrap(), "a/b");
        assert!(safe("./").is_err());
    }
}
