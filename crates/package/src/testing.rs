//! Helpers for tests that opt into generated content. Callers supply their
//! content root (including any `BRI_CONTENT` override); package roles, rather
//! than importer revision numbers, choose the directory.
use std::path::{Path, PathBuf};

pub fn pack_dir(root: &Path, role: &str) -> PathBuf {
    crate::packages::PackageSet::load_root(root)
        .and_then(|set| set.role_dir(root, role))
        .unwrap_or_else(|e| panic!("content role {role} under {}: {e:#}", root.display()))
}

/// The fourteen stock v20 maps, by mission id — the list
/// `bri_client::testing::content_root::V20_MAP_IDS` offers client tests.
/// Every stock map lives in its own Add-On folder since the content
/// restructure; [`map_dir`] resolves these mission ids to those folders.
pub const STOCK_MAP_IDS: [&str; 14] = [
    "v20/add-ons/map_bedroom/bedroom.mis",
    "v20/add-ons/map_kitchen/kitchen.mis",
    "v20/add-ons/map_slopes/slopes.mis",
    "v20/add-ons/map_slate/slate.mis",
    "v20/add-ons/map_bedroomdark/bedroomdark.mis",
    "v20/add-ons/map_construct/construct.mis",
    "v20/add-ons/map_destruct/destruct.mis",
    "v20/add-ons/map_halloween_slate/halloweenslate.mis",
    "v20/add-ons/map_kitchendark/kitchendark.mis",
    "v20/add-ons/map_skylands/skylands.mis",
    "v20/add-ons/map_slate_desert/slatedesert.mis",
    "v20/add-ons/map_slate_sea_revised/slatesearevised.mis",
    "v20/add-ons/map_slate_storm_revised/slatestormrevised.mis",
    "v20/add-ons/map_tutorial/tutorial.mis",
];

/// The directory holding `map_id`'s native `bundle.json`, and the map's
/// catalog id. `map_id` is either a catalog id (`map_bedroom:map/map_bedroom`)
/// or the v20 mission id of a map that lives in an Add-On folder
/// (`v20/add-ons/map_bedroom/bedroom.mis`) — the alias
/// `bri_sim::map_catalog::MapCatalog::get` answers to. The id returned is
/// always the catalog's own, which is what `NativeMap::load` and the scene
/// loaders match a bundle against.
pub fn map_dir(root: &Path, map_id: &str) -> (PathBuf, String) {
    let set = crate::packages::PackageSet::load_root(root)
        .unwrap_or_else(|e| panic!("content packages under {}: {e:#}", root.display()));
    for entry in set.packages.iter().filter(|p| p.role.is_none()) {
        let dir = crate::packages::package_dir(root, entry)
            .unwrap_or_else(|e| panic!("package `{}`: {e:#}", entry.id));
        let declared: serde_json::Value = std::fs::read(dir.join("package.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(serde_json::Value::Null);
        let legacy = map_id.starts_with(&format!("v20/add-ons/{}/", entry.id));
        for provided in declared["provides"].as_array().into_iter().flatten() {
            if provided["kind"].as_str() != Some("map") {
                continue;
            }
            let (Some(id), Some(file)) = (provided["id"].as_str(), provided["file"].as_str())
            else {
                continue;
            };
            if id == map_id || (legacy && map_id.ends_with(".mis")) {
                let bundle_dir = dir
                    .join(file)
                    .parent()
                    .unwrap_or_else(|| panic!("map {id}'s file {file} has no directory"))
                    .to_path_buf();
                return (bundle_dir, id.to_owned());
            }
        }
    }
    panic!(
        "no package under {} provides the map {map_id}",
        root.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::{PackageEntry, PackageSet, Side};

    #[test]
    fn caller_root_and_declared_role_choose_the_pack_even_after_a_rename() {
        let root = std::env::temp_dir().join(format!("bri-role-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for name in ["first", "second"] {
            let content = root.join(name);
            let renamed = content.join(format!("{name}-authored-ui"));
            std::fs::create_dir_all(&renamed).unwrap();
            let set = PackageSet {
                schema_version: 1,
                packages: vec![PackageEntry {
                    id: "fixture_ui".into(),
                    version: "1.0.0".into(),
                    side: Side::Client,
                    dir: format!("{name}-authored-ui"),
                    role: Some("ui_pack".into()),
                }],
            };
            std::fs::write(
                content.join("packages.json"),
                serde_json::to_vec(&set).unwrap(),
            )
            .unwrap();
            assert_eq!(
                pack_dir(&content, "ui_pack"),
                renamed.canonicalize().unwrap()
            );
            assert!(std::panic::catch_unwind(|| pack_dir(&content, "absent_role")).is_err());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_maps_folder_answers_to_its_catalog_id_and_its_v20_mission_id() {
        let root = std::env::temp_dir().join(format!("bri-map-fixture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let content = root.join("content");
        let bedroom = content.join("addons/maps-pack/map_bedroom");
        std::fs::create_dir_all(bedroom.join("map")).unwrap();
        std::fs::write(bedroom.join("map/bundle.json"), br#"{"schema_version":1}"#).unwrap();
        std::fs::write(
            bedroom.join("package.json"),
            br#"{"provides":[{"file":"map/bundle.json","id":"map_bedroom:map/map_bedroom","kind":"map"}]}"#,
        )
        .unwrap();
        let set = PackageSet {
            schema_version: 1,
            packages: vec![PackageEntry {
                id: "map_bedroom".into(),
                version: "1.0.0".into(),
                side: Side::Shared,
                dir: "addons/maps-pack/map_bedroom".into(),
                role: None,
            }],
        };
        std::fs::write(
            content.join("packages.json"),
            serde_json::to_vec(&set).unwrap(),
        )
        .unwrap();
        let expected = bedroom.join("map").canonicalize().unwrap();
        for id in [
            "map_bedroom:map/map_bedroom",
            "v20/add-ons/map_bedroom/bedroom.mis",
        ] {
            let (dir, canonical) = map_dir(&content, id);
            assert_eq!(dir, expected);
            assert_eq!(canonical, "map_bedroom:map/map_bedroom");
        }
        // Another folder's mission id, and an id nothing provides, are panics.
        assert!(
            std::panic::catch_unwind(|| {
                map_dir(&content, "v20/add-ons/map_kitchen/kitchen.mis")
            })
            .is_err()
        );
        assert!(std::panic::catch_unwind(|| map_dir(&content, "hall:map/main")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
