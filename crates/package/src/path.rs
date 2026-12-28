//! The one rule for file names inside a package, used by every reader: the
//! manifest's directory entries, a package's provided files, and the files
//! a client downloads. A name that passes is a plain relative path that
//! means the same file on every platform; [`inside`] then refuses links, so
//! a package reads only its own bytes.
use std::path::{Path, PathBuf};

/// Longest relative path, leaving room under Windows' 260-character limit
/// for the content root or cache directory.
pub const MAX_PATH: usize = 160;
/// Device names Windows resolves in any directory, with any extension.
const WINDOWS_DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "conin$",
    "conout$",
];

/// Why `path` is not a plain relative package path, or None. Forward
/// slashes only; no empty, `.` or `..` parts; no character Windows forbids
/// or gives a meaning (`:` names an alternate data stream); no part ending
/// in a space or dot (Windows drops them); no device names.
pub fn problem(path: &str) -> Option<String> {
    if path.is_empty() || path.len() > MAX_PATH {
        return Some(format!("path must be 1-{MAX_PATH} bytes"));
    }
    if path
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Some("path has a character Windows forbids or a control character".into());
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Some("path must be relative, without empty, `.` or `..` parts".into());
        }
        if segment.ends_with([' ', '.']) {
            return Some("a path part may not end in a space or dot".into());
        }
        let stem = segment.split('.').next().unwrap_or_default();
        if WINDOWS_DEVICES.contains(&stem.to_ascii_lowercase().as_str()) {
            return Some(format!("`{segment}` is a Windows device name"));
        }
    }
    None
}

/// `root/path`, provided `path` passes [`problem`] and no part of it is a
/// link (a symlink, or a junction on Windows) that could lead outside
/// `root`. Parts that do not exist yet are fine.
pub fn inside(root: &Path, path: &str) -> Result<PathBuf, String> {
    if let Some(problem) = problem(path) {
        return Err(format!("`{path}`: {problem}"));
    }
    let mut at = root.to_path_buf();
    match std::fs::symlink_metadata(root) {
        Ok(meta) if bri_files::is_link(&meta) => {
            return Err(format!("Package root {} is a link", root.display()));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", root.display())),
    }
    for segment in path.split('/') {
        at.push(segment);
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if bri_files::is_link(&meta) => {
                return Err(format!(
                    "`{path}` goes through a link; packages may not contain links"
                ));
            }
            Ok(_) => {}
            // A missing parent is valid for a staged write, but the remaining
            // segments still belong to the returned path.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", at.display())),
        }
    }
    Ok(at)
}

/// Resolve a proposed output before making any directories or opening any
/// file. All existing aliases are resolved to their canonical location for
/// comparison with each protected source. The target itself (or closest
/// existing parent of a fresh target) must not be a link. Existing ordinary
/// generated files may be returned; replace those atomically rather than
/// truncating a possible hard link.
pub fn protected_destination(path: &Path, sources: &[&Path]) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut current = absolute.as_path();
    let mut missing = Vec::new();
    let mut resolved = loop {
        match std::fs::symlink_metadata(current) {
            Ok(meta) => {
                if bri_files::is_link(&meta) {
                    return Err(format!("linked output: {}", current.display()));
                }
                // Resolve intermediate aliases, including platform paths
                // such as macOS /var; all subsequent writes use this path.
                break current
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", current.display()))?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let name = current
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| "invalid output name".to_string())?;
                missing.push(name);
                current = current
                    .parent()
                    .ok_or_else(|| "output has no parent".to_string())?;
            }
            Err(e) => return Err(format!("{}: {e}", current.display())),
        }
    };
    for name in missing.into_iter().rev() {
        resolved = inside(&resolved, name)?;
    }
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
        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        if compare(&resolved).starts_with(compare(&source)) {
            return Err(format!(
                "Output must stay outside the read-only source {}",
                source.display()
            ));
        }
    }
    Ok(resolved)
}

/// Resolve a protected output and require the final path to be absent,
/// including a dangling filesystem link. This performs no writes.
pub fn fresh_destination(path: &Path, sources: &[&Path]) -> Result<PathBuf, String> {
    let destination = protected_destination(path, sources)?;
    match std::fs::symlink_metadata(&destination) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(destination),
        Err(e) => Err(format!("{}: {e}", destination.display())),
        Ok(_) => Err(format!(
            "Output {} already exists; choose a fresh directory",
            destination.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_parents_do_not_truncate_a_staged_path() {
        let root = std::env::temp_dir().join(format!("bri-missing-path-{}", std::process::id()));
        assert_eq!(
            inside(&root, "new/assets/model.json").unwrap(),
            root.join("new/assets/model.json")
        );
    }

    #[test]
    fn proposed_outputs_do_not_create_protected_parents() {
        let root = std::env::temp_dir().join(format!("bri-output-{}", std::process::id()));
        std::fs::create_dir_all(root.join("source")).unwrap();
        let source = root.join("source");
        let protected = source.join("missing/new-output");
        assert!(fresh_destination(&protected, &[&source]).is_err());
        assert!(!source.join("missing").exists());
        let allowed = root.join("outside/missing/output");
        assert_eq!(
            fresh_destination(&allowed, &[&source]).unwrap(),
            root.canonicalize().unwrap().join("outside/missing/output")
        );
        assert!(!root.join("outside").exists());
        assert!(fresh_destination(&source, &[]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unsafe_names_are_refused() {
        for path in [
            "",
            "../x",
            "a/../x",
            "/abs",
            "a\\b",
            "a//b",
            "./a",
            "main.rhai:stream",
            "C:/x",
            "trailing.",
            "space ",
            "con.json",
            "a/NUL",
            "bad\u{7}",
            &"x".repeat(MAX_PATH + 1),
        ] {
            assert!(problem(path).is_some(), "{path:?} accepted");
        }
        for path in ["main.rhai", "models/creeper.glb", "a.b/c-d_e.json"] {
            assert!(problem(path).is_none(), "{path:?} refused");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_directory_junction_is_refused() {
        let root = std::env::temp_dir().join(format!("bri-junction-{}", std::process::id()));
        let inside_root = root.join("package");
        let outside = root.join("outside");
        std::fs::create_dir_all(&inside_root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("file"), "x").unwrap();
        let link = inside_root.join("junction");
        let status = std::process::Command::new("cmd.exe")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(inside(&inside_root, "junction/file").is_err());
        assert!(inside(&link, "file").is_err());
        // Remove the junction itself, not its target.
        std::fs::remove_dir(&link).unwrap();
        assert_eq!(std::fs::read_to_string(outside.join("file")).unwrap(), "x");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_are_refused() {
        let root = std::env::temp_dir().join(format!("bri-path-{}", std::process::id()));
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/f"), "x").unwrap();
        let _ = std::fs::remove_file(root.join("link"));
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
        assert!(inside(&root, "real/f").is_ok());
        assert!(inside(&root, "link/f").is_err());
        assert!(inside(&root, "real/missing").is_ok());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
