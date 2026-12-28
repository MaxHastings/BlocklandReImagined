//! Embeds `ports/` (the verified-ports list and each port's files) so the
//! importer the game ships applies ports with no files beside it.
use std::{fmt::Write, path::Path};

fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("read embedded port directory")
        .collect::<std::io::Result<_>>()
        .expect("read embedded port entry");
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let path = e.path();
        let meta = std::fs::symlink_metadata(&path).expect("inspect embedded port");
        let linked = meta.file_type().is_symlink();
        #[cfg(windows)]
        let linked = {
            use std::os::windows::fs::MetadataExt;
            linked || meta.file_attributes() & 0x400 != 0
        };
        assert!(
            !linked,
            "Embedded ports cannot contain links: {}",
            path.display()
        );
        if meta.is_dir() {
            walk(&path, root, out);
        } else {
            assert!(meta.is_file(), "Embedded ports require regular files");
            out.push(
                path.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ports");
    println!("cargo:rerun-if-changed=ports");
    let mut files = vec![];
    walk(&root, &root, &mut files);
    let mut src = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for f in &files {
        let abs = root.join(f);
        writeln!(
            src,
            "    ({f:?}, include_bytes!({:?})),",
            abs.to_string_lossy()
        )
        .unwrap();
    }
    src.push_str("];\n");
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("ports.rs");
    std::fs::write(out, src).unwrap();
}
