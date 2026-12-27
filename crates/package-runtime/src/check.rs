//! Check one Add-On folder the way the game will read it, and say what it
//! is: which side runs it, what it provides, what it may do and what it
//! needs. Dependencies are looked up among the folder's siblings, so a
//! folder of Add-Ons checks as a set. Nothing is run.
use crate::{
    Catalog,
    manifest::{MANIFEST_FILE, Manifest},
    script::Runtime,
};
use bri_package::{
    capability,
    diag::{Diagnostic, Severity},
    packages::{PackageEntry, PackageSet, Side},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
};

/// Sibling folders read while looking for dependencies.
const MAX_SIBLINGS: usize = 4096;
// Native client content policies (client/src/content.rs). A map's provided
// bundle uses its stricter Kind::Map limit; scene and model are subordinate.
const INDEX_LIMIT: u64 = 32 << 20;
const GEOMETRY_LIMIT: u64 = 256 << 20;
const MAP_GEOMETRY_LIMIT: u64 = 1024 << 20;

fn confined(root: &Path, name: &str) -> io::Result<PathBuf> {
    bri_package::path::inside(root, name).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn read(root: &Path, name: &str, limit: u64) -> io::Result<Vec<u8>> {
    bri_files::read_file_bounded(&confined(root, name)?, limit)
}

fn regular(root: &Path, name: &str, limit: u64) -> Option<PathBuf> {
    let path = confined(root, name).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.is_file() && meta.len() <= limit).then_some(path)
}

fn read_optional(root: &Path, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
    match read(root, name, limit) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub ok: bool,
    /// The checked Add-On first, then the dependencies found beside it.
    pub add_ons: Vec<AddOnView>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AddOnView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub folder: String,
    pub side: Side,
    pub provides: Vec<ProvideView>,
    /// What it may do, in the words players see.
    pub capabilities: Vec<CapabilityView>,
    pub dependencies: BTreeMap<String, String>,
    pub optional_dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProvideView {
    pub kind: String,
    pub id: String,
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CapabilityView {
    pub name: String,
    pub meaning: String,
}

/// The side an Add-On providing these kinds loads on, or None when it
/// mixes server behaviour with client visuals (which no side can load). The
/// same rule the Add-Ons screen uses.
pub fn side_for<'a>(kinds: impl IntoIterator<Item = &'a str>) -> Option<Side> {
    bri_package::library::side_for_kinds(kinds)
}

fn manifest_id(dir: &Path) -> Option<String> {
    let bytes = read(dir, MANIFEST_FILE, bri_package::library::MAX_MANIFEST_BYTES).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    value.get("id")?.as_str().map(str::to_owned)
}

/// Packages kept in an Add-On folder's subfolders - a unified Add-On holds
/// its host rules beside its assets, and the game's lists name them by their
/// nested dir - up to the library's scan depth.
fn collect_nested(
    dir: &Path,
    parent: &Path,
    depth: usize,
    visited: &mut usize,
    out: &mut BTreeMap<String, String>,
) {
    if depth > bri_package::library::MAX_SCAN_DEPTH || *visited >= MAX_SIBLINGS {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        *visited += 1;
        if *visited > MAX_SIBLINGS {
            return;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir()
            || std::fs::symlink_metadata(entry.path())
                .map_or(true, |meta| bri_files::is_link(&meta))
        {
            continue;
        }
        let file_name = entry.file_name();
        let Some(child_name) = file_name.to_str() else {
            continue;
        };
        if child_name.starts_with('.') || child_name.eq_ignore_ascii_case("target") {
            continue;
        }
        let path = entry.path();
        if let Some(id) = manifest_id(&path) {
            out.entry(id).or_insert_with(|| {
                path.strip_prefix(parent)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| child_name.to_owned())
            });
        } else {
            collect_nested(&path, parent, depth + 1, visited, out);
        }
    }
}

/// Check the Add-On in `folder`.
pub fn check(folder: &Path) -> Report {
    check_in(folder, None)
}

// A co-located component shares the wrapper's authoring workspace with
// ordinary siblings and other wrappers. All catalog paths stay below it.
fn check_in(folder: &Path, scope: Option<&Path>) -> Report {
    if folder.join(bri_package::addon::FILE).is_file() {
        return match bri_package::addon::Layout::load(folder) {
            Err(error) => Report {
                ok: false,
                add_ons: vec![],
                diagnostics: vec![Diagnostic::error("check.layout", format!("{error:#}"))],
            },
            Ok(layout) => {
                let mut report = check_in(&folder.join(&layout.content), folder.parent());
                if let Some(server) = layout.server {
                    let other = check_in(&folder.join(server), folder.parent());
                    report.ok &= other.ok;
                    for addon in other.add_ons {
                        if !report.add_ons.iter().any(|a| a.id == addon.id) {
                            report.add_ons.push(addon);
                        }
                    }
                    for diagnostic in other.diagnostics {
                        if !report.diagnostics.contains(&diagnostic) {
                            report.diagnostics.push(diagnostic);
                        }
                    }
                }
                report
            }
        };
    }
    let mut diagnostics = Vec::new();
    let fail = |diagnostics: Vec<Diagnostic>| Report {
        ok: false,
        add_ons: vec![],
        diagnostics,
    };
    let raw_parent = scope.or_else(|| folder.parent());
    let name = raw_parent
        .and_then(|p| folder.strip_prefix(p).ok())
        .and_then(|p| p.to_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.replace('\\', "/"));
    let (Some(parent), Some(name)) = (
        raw_parent.map(|p| {
            if p.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                p.to_path_buf()
            }
        }),
        name,
    ) else {
        return fail(vec![
            Diagnostic::error(
                "check.folder",
                format!("{} is not an Add-On folder", folder.display()),
            )
            .hint("pass the folder that holds package.json"),
        ]);
    };
    let Some(target) = manifest_id(folder) else {
        return fail(vec![
            Diagnostic::error(
                "check.manifest",
                format!(
                    "{} has no readable {MANIFEST_FILE} with an id",
                    folder.display()
                ),
            )
            .hint("an Add-On is a folder with package.json; see docs/modding/README.md"),
        ]);
    };
    // Every sibling Add-On by id, for dependencies - including the packages
    // a unified Add-On keeps in its subfolders.
    let mut siblings = BTreeMap::new();
    siblings.insert(target.clone(), name.to_owned());
    let mut visited = 0usize;
    if let Ok(dirs) = std::fs::read_dir(&parent) {
        for dir in dirs.flatten().take(MAX_SIBLINGS) {
            if std::fs::symlink_metadata(dir.path())
                .map_or(true, |m| !m.is_dir() || bri_files::is_link(&m))
            {
                continue;
            }
            let Some(dir_name) = dir.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if dir_name != name
                && let Some(id) = manifest_id(&dir.path())
            {
                siblings.entry(id).or_insert_with(|| dir_name.clone());
            }
            if dir.path().join(bri_package::addon::FILE).is_file()
                && let Ok(layout) = bri_package::addon::Layout::load(&dir.path())
            {
                for component in
                    std::iter::once(layout.content.as_str()).chain(layout.server.as_deref())
                {
                    if let Some(id) = manifest_id(&dir.path().join(component)) {
                        siblings
                            .entry(id)
                            .or_insert_with(|| format!("{dir_name}/{component}"));
                    }
                }
            }
            collect_nested(&dir.path(), &parent, 1, &mut visited, &mut siblings);
        }
    }
    // The Add-On and everything it needs, in the order found.
    let mut found: Vec<(Manifest, String)> = Vec::new();
    let mut queue = VecDeque::from([target.clone()]);
    while let Some(id) = queue.pop_front() {
        if found.iter().any(|(m, _)| m.id == id) {
            continue;
        }
        let dir = siblings[&id].clone();
        let bytes = match read(
            &parent,
            &format!("{dir}/{MANIFEST_FILE}"),
            bri_package::library::MAX_MANIFEST_BYTES,
        ) {
            Ok(bytes) => bytes,
            Err(e) => {
                diagnostics.push(
                    Diagnostic::error("check.manifest", e.to_string())
                        .at(format!("{id}/{MANIFEST_FILE}")),
                );
                if id == target {
                    return fail(diagnostics);
                }
                continue;
            }
        };
        match Manifest::parse(&bytes, &id) {
            Ok(manifest) => {
                for dependency in manifest.dependencies.keys() {
                    if bri_package::id::is_reserved(dependency) {
                        // The base game's own packages are always there.
                        continue;
                    } else if siblings.contains_key(dependency) {
                        queue.push_back(dependency.clone());
                    } else {
                        diagnostics.push(
                            Diagnostic::error(
                                "check.dependency.not_found",
                                format!("`{id}` needs `{dependency}`, which is not beside it"),
                            )
                            .at(format!("{id}/{MANIFEST_FILE}"))
                            .hint(format!(
                                "put the `{dependency}` folder next to `{dir}` to check them together"
                            )),
                        );
                    }
                }
                // An optional one beside it is checked with it; a missing
                // one is fine.
                for dependency in manifest.optional_dependencies.keys() {
                    if !bri_package::id::is_reserved(dependency)
                        && siblings.contains_key(dependency)
                    {
                        queue.push_back(dependency.clone());
                    }
                }
                // A companion (an Add-On's host rules) is part of it: the
                // game turns it on and off with the Add-On, reports its
                // problems as the Add-On's, and its commands are what the
                // Add-On's binds and weapons send to, so the check loads it
                // beside it. One the Add-On names but nothing beside it
                // carries is simply missing, and said so.
                for companion in &manifest.companions {
                    if siblings.contains_key(companion)
                        && !queue.contains(companion)
                        && !found.iter().any(|(m, _)| m.id == *companion)
                    {
                        queue.push_back(companion.clone());
                    }
                }
                found.push((manifest, dir));
            }
            Err(mut problems) => {
                diagnostics.append(&mut problems);
                if id == target {
                    return fail(diagnostics);
                }
            }
        }
    }
    let mut set = PackageSet {
        schema_version: 1,
        packages: vec![],
    };
    let mut add_ons = Vec::new();
    for (manifest, dir) in &found {
        let side = bri_package::library::side_for_package(
            manifest.provides.iter().map(|p| p.kind.as_str()),
            bri_package::library::CodeOwner::of(manifest.client.as_ref()),
        )
        .unwrap_or_else(|| {
            diagnostics.push(
                Diagnostic::error(
                    "check.mixed_sides",
                    format!("`{}` has both server behaviour and client visuals or code", manifest.id),
                )
                .at(format!("{}/{MANIFEST_FILE}", manifest.id))
                .hint("split it into two Add-Ons: one for the server rules, one for models, HUD panels and client code, the second depending on the first"),
            );
            Side::Shared
        });
        set.packages.push(PackageEntry {
            id: manifest.id.clone(),
            version: manifest.version.clone(),
            side,
            dir: dir.clone(),
            role: None,
        });
        add_ons.push(AddOnView {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            folder: dir.clone(),
            side,
            provides: manifest
                .provides
                .iter()
                .map(|p| ProvideView {
                    kind: p.kind.clone(),
                    id: p.id.clone(),
                    file: p.file.clone(),
                })
                .collect(),
            capabilities: manifest
                .capabilities
                .iter()
                .map(|c| CapabilityView {
                    name: c.clone(),
                    meaning: capability::describe(c).unwrap_or("").into(),
                })
                .collect(),
            dependencies: manifest.dependencies.clone(),
            optional_dependencies: manifest.optional_dependencies.clone(),
        });
    }
    // As the host loads it (and compiles its scripts), then as a player does.
    match Catalog::load(&parent, &set, true) {
        Ok(catalog) => match Runtime::compile(&catalog) {
            Ok(runtime) => diagnostics.extend(runtime.unknown_calls()),
            Err(mut problems) => diagnostics.append(&mut problems),
        },
        Err(mut problems) => diagnostics.append(&mut problems),
    }
    if let Err(mut problems) = Catalog::load(&parent, &set, false) {
        diagnostics.append(&mut problems);
    }
    let mut ui_pixels_left = bri_content::screen_image::ImagePack::MAX_SET_PIXELS;
    for (manifest, dir) in &found {
        diagnostics.extend(imported_brick_problems(&parent.join(dir), &manifest.id));
        diagnostics.extend(ui_image_problems(
            &parent.join(dir),
            &manifest.id,
            &mut ui_pixels_left,
        ));
    }
    // Weapons are merged by the engine's content loading rather than the
    // catalog, from `assets/weapons.json` whether or not `provides` lists it.
    // Every sound the set declares, lower case, and whether it loops.
    let mut sounds = BTreeMap::new();
    for (manifest, dir) in &found {
        let folder = parent.join(dir);
        let bytes = match read_optional(
            &folder,
            "assets/weapons.json",
            crate::content::Kind::Weapons.max_bytes() as u64,
        ) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(e) => {
                diagnostics.push(
                    Diagnostic::error("check.weapons", e.to_string())
                        .at(format!("{}/assets/weapons.json", manifest.id)),
                );
                continue;
            }
        };
        let pack = match bri_weapons::Pack::from_json(&bytes) {
            Ok(pack) => pack,
            Err(e) => {
                diagnostics.push(
                    Diagnostic::error("check.weapons", format!("{e:#}"))
                        .at(format!("{}/assets/weapons.json", manifest.id))
                        .hint("compare it with packages/samples/sample-bubble-blaster/assets/weapons.json"),
                );
                continue;
            }
        };
        sounds.extend(
            pack.sounds
                .iter()
                .map(|(key, def)| (key.to_ascii_lowercase(), def.looping)),
        );
        diagnostics.extend(crate::timing::weapon_timing(
            &pack,
            &format!("{}/assets/weapons.json", manifest.id),
        ));
        // The Add-On's own models (model files beside weapons.json) and
        // the PNG each of their materials names.
        let Ok(assets) = confined(&folder, "assets") else {
            continue;
        };
        let models: std::collections::BTreeSet<&str> = pack
            .items
            .values()
            .map(|i| i.model.as_str())
            .chain(pack.images.values().map(|i| i.model.as_str()))
            .chain(pack.projectiles.values().map(|p| p.model.as_str()))
            .collect();
        let own = |m: &str| bri_gltf::is_model_file(m);
        for model in models.iter().filter(|m| own(m)) {
            if let Some(problem) = own_model_problem(&assets, model) {
                diagnostics.push(
                    Diagnostic::warning("check.weapons.model", problem)
                        .at(format!("{}/assets/{model}", manifest.id))
                        .hint("an item's own model is a native model whose materials each name a PNG beside it"),
                );
            }
        }
        // Each sound file it ships, through the game's own decoder: a file
        // the game cannot decode loads with the Add-On but plays silence.
        // (A `stock` sound is the installed game's copy, not the Add-On's.)
        for (profile, def) in pack.sounds.iter().filter(|(_, d)| !d.stock) {
            // A checked package is never merged, so no sound carries a
            // package stamp: its own directory serves as both roots.
            let loaded = bri_package::path::inside(
                &bri_weapons::sound_root(&assets, &assets, def),
                &def.file,
            )
            .and_then(|path| {
                if def.music {
                    bri_audio::bank::SoundAsset::music_file(profile, &path)
                } else {
                    bri_audio::bank::SoundAsset::decoded_file(profile, &path, 1.0, 2.0)
                }
            });
            if let (Ok(asset), Some(declared)) = (&loaded, def.seconds) {
                let actual = match &asset.data {
                    bri_audio::bank::ClipData::Pcm(pcm) => Some(pcm.duration_seconds()),
                    bri_audio::bank::ClipData::Stream(_) => None,
                    // Streamed at play time; its length is not known here.
                    bri_audio::bank::ClipData::Live(_) => None,
                };
                if let Some(actual) = actual.filter(|a| (a - f64::from(declared)).abs() > 0.05) {
                    diagnostics.push(
                        Diagnostic::error(
                            "check.sound.seconds",
                            format!(
                                "sound {profile} says it plays {declared} s but the file plays {actual:.3} s"
                            ),
                        )
                        .at(format!("{}/assets/{}", manifest.id, def.file))
                        .hint("set `seconds` to the file's length, or leave it out"),
                    );
                }
            }
            if let Err(e) = loaded {
                diagnostics.push(
                    Diagnostic::error(
                        "check.sound",
                        format!("sound {profile} will not play: {e}"),
                    )
                    .at(format!("{}/assets/{}", manifest.id, def.file))
                    .hint("the game plays PCM WAV and Ogg Vorbis files of up to 8 MiB and 30 seconds (10 minutes for a `music` track); re-export it as 16-bit PCM WAV or Ogg Vorbis"),
                );
            }
        }
        // Presentation is how items look. Without it the game still loads
        // the Add-On: items use their own models, or the stock models and
        // icons they name, and one the base game lacks shows no model and
        // its first letter.
        let borrows = models.iter().any(|m| !m.is_empty() && !own(m));
        if let Some(problem) = presentation_problem(&assets, &bytes).filter(|_| borrows) {
            diagnostics.push(
                Diagnostic::warning("check.weapons.presentation", problem)
                    .at(format!("{}/assets/presentation.json", manifest.id))
                    .hint("items then use the stock models and icons they name; run bri-import-addon to convert the Add-On's own art"),
            );
        }
    }
    // Each vehicle's engine sound, against the sounds the set declares.
    for (manifest, dir) in &found {
        for provided in manifest.provides.iter().filter(|p| p.kind == "vehicles") {
            let Ok(bytes) = read(
                &parent.join(dir),
                &provided.file,
                crate::content::Kind::Vehicles.max_bytes() as u64,
            ) else {
                continue;
            };
            diagnostics.extend(engine_sound_problems(
                &bytes,
                &sounds,
                &format!("{}/{}", manifest.id, provided.file),
            ));
        }
    }
    // Each map, the way the game will load it: scene, models, textures,
    // spawn points and lights.
    for (manifest, dir) in &found {
        for provided in manifest.provides.iter().filter(|p| p.kind == "map") {
            let Ok(bundle) = confined(&parent.join(dir), &provided.file) else {
                continue;
            };
            let at = format!("{}/{}", manifest.id, provided.file);
            diagnostics.extend(map_problems(&bundle, &provided.id, &at));
        }
    }
    // The state each behaviour declares, against the limits it will meet.
    for (manifest, dir) in &found {
        for provided in manifest.provides.iter().filter(|p| p.kind == "behaviour") {
            let Ok(bytes) = read(
                &parent.join(dir),
                &provided.file,
                crate::content::Kind::Behaviour.max_bytes() as u64,
            ) else {
                continue;
            };
            if let Ok(behaviour) = serde_json::from_slice::<crate::content::Behaviour>(&bytes) {
                diagnostics.extend(crate::timing::state_budget(&manifest.id, &behaviour));
            }
        }
    }
    // Missing dependencies are reported above, with where to put them.
    diagnostics.retain(|d| d.code != "set.dependency.missing");
    let mut seen = Vec::new();
    diagnostics.retain(|d| {
        let new = !seen.contains(d);
        if new {
            seen.push(d.clone());
        }
        new
    });
    Report {
        ok: !diagnostics.iter().any(|d| d.severity == Severity::Error),
        add_ons,
        diagnostics,
    }
}

/// Same native index and byte admission as the actual client loader.
fn ui_image_problems(folder: &Path, owner: &str, pixels_left: &mut u64) -> Vec<Diagnostic> {
    let assets = folder.join("assets");
    let mut inspect = || -> anyhow::Result<()> {
        let Some(index) = read_optional(folder, "assets/ui-images.json", 16 * 1024 * 1024)? else {
            return Ok(());
        };
        let pack: bri_content::screen_image::ImagePack = serde_json::from_slice(&index)?;
        pack.validate(owner)?;
        anyhow::ensure!(
            pack.pixels() <= *pixels_left,
            "Enabled UI image indexes exceed 64 million pixels"
        );
        *pixels_left -= pack.pixels();
        for entry in pack.images {
            entry.verify(&read(
                &assets,
                &entry.file,
                bri_content::screen_image::ImageEntry::MAX_BYTES,
            )?)?;
        }
        Ok(())
    };
    match inspect() {
        Ok(()) => vec![],
        Err(error) => vec![
            Diagnostic::error("check.ui_images", format!("{error:#}"))
                .at(format!("{owner}/assets/ui-images.json")),
        ],
    }
}

/// Imported brick declarations do not load on their own: the runtime uses
/// the generated stock catalog, mesh bindings and collision recipes.
fn imported_brick_problems(folder: &Path, id: &str) -> Vec<Diagnostic> {
    let bytes = match read_optional(
        folder,
        "assets/bricks.json",
        crate::content::Kind::Bricks.max_bytes() as u64,
    ) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return vec![],
        Err(e) => {
            return vec![
                Diagnostic::error("check.bricks.source", e.to_string())
                    .at(format!("{id}/assets/bricks.json")),
            ];
        }
    };
    let source: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            return vec![
                Diagnostic::error(
                    "check.bricks.source",
                    format!("invalid brick declarations: {e}"),
                )
                .at(format!("{id}/assets/bricks.json")),
            ];
        }
    };
    let Some(entries) = source.get("bricks").and_then(|v| v.as_array()) else {
        return vec![
            Diagnostic::error(
                "check.bricks.source",
                "brick declarations have no bricks array",
            )
            .at(format!("{id}/assets/bricks.json")),
        ];
    };
    if entries.is_empty() {
        return vec![];
    }
    let declared: Vec<String> = entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            entry
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .map_or_else(|| format!("<entry {i} without id>"), str::to_owned)
        })
        .collect();
    let catalog = read(
        folder,
        "assets/brick-catalog/stock-catalog.json",
        INDEX_LIMIT,
    )
    .ok()
    .and_then(|b| serde_json::from_slice::<bri_content::brick::Catalog>(&b).ok())
    .filter(|c| c.schema_version == 1);
    let audit = read(
        folder,
        "assets/brick-catalog/catalog-audit.json",
        INDEX_LIMIT,
    )
    .ok()
    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let collisions = read(
        folder,
        "assets/brick-catalog/native-collisions.json",
        INDEX_LIMIT,
    )
    .ok()
    .and_then(|b| serde_json::from_slice::<bri_content::collision::CollisionLibrary>(&b).ok())
    .filter(|c| c.schema_version == 1);
    let loadable = |name: &str| {
        let (Some(catalog), Some(audit), Some(collisions)) = (&catalog, &audit, &collisions) else {
            return false;
        };
        let Some(entry) = catalog.bricks.iter().find(|b| b.id == name) else {
            return false;
        };
        let Some(binding) = audit
            .get("resolved_meshes")
            .and_then(|v| v.as_array())
            .and_then(|a| {
                a.iter()
                    .find(|v| v.get("id").and_then(|x| x.as_str()) == Some(name))
            })
        else {
            return false;
        };
        let Some(file) = binding.get("native_mesh") else {
            // Runtime borrows this shape from the base game; the checker has
            // no base catalog, so only the base namespace can be recognized.
            return entry.mesh_id.starts_with("v20/");
        };
        let Some(file) = file
            .as_str()
            .filter(|f| !f.is_empty() && !f.contains(['/', '\\', ':']))
        else {
            return false;
        };
        let mesh = confined(folder, "assets/brick-catalog")
            .ok()
            .and_then(|dir| read(&dir, file, GEOMETRY_LIMIT).ok())
            .and_then(|b| serde_json::from_slice::<bri_content::brick::Brick>(&b).ok());
        mesh.is_some_and(|m| m.id == entry.mesh_id && m.validate().is_ok())
            && collisions
                .bodies
                .iter()
                .any(|c| c.id == name && c.validate().is_ok())
    };
    let missing: Vec<_> = declared.iter().filter(|name| !loadable(name)).collect();
    if missing.is_empty() {
        return vec![];
    }
    vec![Diagnostic::error("check.bricks.incomplete", format!("{} of {} declared bricks have a loadable catalog binding; unavailable: {}", declared.len() - missing.len(), declared.len(), missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")))
        .at(format!("{id}/assets/brick-catalog"))
        .hint("install the declared source dependencies and reimport; each brick needs a runtime catalog, mesh binding and collision recipe")]
}

/// What is wrong with the engine and skid sounds a vehicles pack (`bytes`, at
/// `at`) names: an Add-On sound (a namespaced key) that no weapons pack in
/// the set declares, or one that does not loop. A key without a namespace
/// is one of the game's own sounds.
fn engine_sound_problems(
    bytes: &[u8],
    sounds: &BTreeMap<String, bool>,
    at: &str,
) -> Vec<Diagnostic> {
    let Ok(pack) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return vec![];
    };
    let definitions = pack.get("definitions").and_then(|d| d.as_array());
    let mut problems = Vec::new();
    for d in definitions.into_iter().flatten() {
        let vehicle = d.get("id").and_then(|i| i.as_str()).unwrap_or("?");
        let layers = d
            .get("engine_layers")
            .and_then(|l| l.as_array())
            .into_iter()
            .flatten()
            .map(|layer| (layer, "engine layer"));
        let singles = [("engine_sound", "engine sound"), ("skid", "skid sound")]
            .into_iter()
            .filter_map(|(field, what)| Some((d.get(field)?, what)));
        for (entry, what) in singles.chain(layers) {
            let Some(sound) = entry.get("sound").and_then(|s| s.as_str()) else {
                continue;
            };
            match sounds.get(&sound.to_ascii_lowercase()) {
                Some(true) => {}
                Some(false) => problems.push(
                    Diagnostic::warning(
                        "check.vehicles.engine_sound",
                        format!("{vehicle}'s {what} {sound} plays once instead of looping"),
                    )
                    .at(at.to_owned())
                    .hint("declare it with \"looping\": true in the weapons pack's sounds"),
                ),
                None if sound.contains(':') => problems.push(
                    Diagnostic::error(
                        "check.vehicles.engine_sound",
                        format!("{vehicle}'s {what} {sound} is not declared"),
                    )
                    .at(at.to_owned())
                    .hint("add it to the sounds of the Add-On's assets/weapons.json, with \"looping\": true"),
                ),
                None => {}
            }
        }
    }
    problems
}

/// Why an item's own model `model` (relative to `assets`) will not draw,
/// if it will not: missing, unreadable, or a material without its PNG.
fn own_model_problem(assets: &Path, model: &str) -> Option<String> {
    let Some(file) = regular(assets, model, GEOMETRY_LIMIT) else {
        return Some(format!("model {model} is not a bounded file in the Add-On"));
    };
    let value: serde_json::Value = match bri_files::read_file_bounded(&file, GEOMETRY_LIMIT)
        .map(|b| serde_json::from_slice(&b))
    {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => return Some(format!("model {model} does not read: {e}")),
        Err(e) => return Some(format!("model {model} does not read: {e}")),
    };
    let folder = file.parent().unwrap_or(assets);
    let materials = value.get("materials").and_then(|m| m.as_array());
    for name in materials
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("name")?.as_str())
    {
        if regular(folder, &format!("{name}.png"), INDEX_LIMIT).is_none() {
            return Some(format!(
                "material {name} of {model} has no {name}.png beside it"
            ));
        }
    }
    None
}

/// Why the item presentation beside a weapons pack will not be used, if
/// it will not: missing, unreadable, or written for other `weapons` bytes.
fn presentation_problem(assets: &Path, weapons: &[u8]) -> Option<String> {
    use sha2::Digest;
    let Ok(bytes) = read(assets, "presentation.json", INDEX_LIMIT) else {
        return Some("weapons.json has no presentation.json beside it".into());
    };
    let value: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(e) => return Some(format!("presentation.json does not read: {e}")),
    };
    let expected = format!("{:x}", sha2::Sha256::digest(weapons));
    (value.get("weapons_sha256").and_then(|v| v.as_str()) != Some(expected.as_str()))
        .then(|| "presentation.json was made for a different weapons.json".into())
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, a) in self.add_ons.iter().enumerate() {
            if i == 1 {
                writeln!(f, "Checked with what it needs:")?;
            }
            writeln!(f, "{} ({} {}) in {}", a.name, a.id, a.version, a.folder)?;
            let runs = match a.side {
                Side::Server => "the host only; players never download it",
                Side::Client => "each player's game; other players don't need it",
                Side::Shared => "everyone; players download it when they join",
            };
            writeln!(f, "  Runs on: {runs}")?;
            for p in &a.provides {
                writeln!(f, "  Provides {} {} ({})", p.kind, p.id, p.file)?;
            }
            for c in &a.capabilities {
                writeln!(f, "  Can {}", c.meaning)?;
            }
            for (id, requirement) in &a.dependencies {
                writeln!(f, "  Needs {id} {requirement}")?;
            }
            for (id, requirement) in &a.optional_dependencies {
                writeln!(f, "  Uses {id} {requirement} when it is on")?;
            }
        }
        for d in &self.diagnostics {
            writeln!(f, "{d}")?;
        }
        if self.ok {
            write!(f, "OK: the game can load this Add-On.")
        } else {
            write!(f, "Not loadable: fix the errors above.")
        }
    }
}

/// What keeps the map in `bundle` (a map Add-On's `bundle.json`, `at` for
/// messages) from loading or playing as its author expects. The index
/// itself is checked with the rest of the Add-On (`content.map`); this
/// follows what it names.
fn map_problems(bundle: &Path, id: &str, at: &str) -> Vec<Diagnostic> {
    use bri_content::scene::{Kind, Scene};
    const GUIDE: &str =
        "see docs/modding/maps.md, or reimport the map with bri-import-addon gltf --kind map";
    let mut out = Vec::new();
    let Some(root) = bundle.parent() else {
        return out;
    };
    let Ok(index) =
        bri_files::read_file_bounded(bundle, crate::content::Kind::Map.max_bytes() as u64)
            .map_err(|e| e.to_string())
            .and_then(|b| {
                serde_json::from_slice::<serde_json::Value>(&b).map_err(|e| e.to_string())
            })
    else {
        return out;
    };
    // Bundle files sit flat beside bundle.json.
    let file = |name: &str, limit| {
        if name.contains('/') {
            return None;
        }
        regular(root, name, limit)
    };
    let map = index["maps"]
        .as_array()
        .and_then(|m| m.iter().find(|m| m["id"].as_str() == Some(id)));
    let Some(scene_file) = map.and_then(|m| m["file"].as_str()) else {
        return out;
    };
    let Some(scene_path) = file(scene_file, INDEX_LIMIT) else {
        out.push(
            Diagnostic::error(
                "check.map",
                format!("the map's scene {scene_file} is not beside bundle.json"),
            )
            .at(at)
            .hint(GUIDE),
        );
        return out;
    };
    let scene: Scene = match bri_files::read_file_bounded(&scene_path, INDEX_LIMIT)
        .map_err(anyhow::Error::from)
        .and_then(|b| Ok(serde_json::from_slice(&b)?))
    {
        Ok(scene) => scene,
        Err(e) => {
            out.push(
                Diagnostic::error(
                    "check.map",
                    format!("scene {scene_file} does not read: {e:#}"),
                )
                .at(at)
                .hint(GUIDE),
            );
            return out;
        }
    };
    let scene_at = format!("{at} → {scene_file}");
    if scene.id != id {
        out.push(
            Diagnostic::error(
                "check.map",
                format!(
                    "scene {scene_file} is map {}, but bundle.json says {id}",
                    scene.id
                ),
            )
            .at(&scene_at),
        );
    }
    if !scene.nodes.iter().any(|n| matches!(n.kind, Kind::Spawn)) {
        out.push(
            Diagnostic::error("check.map", "the map has no spawn point, so players have nowhere to start")
                .at(&scene_at)
                .hint("in Blender, add an Empty named spawn where players start (spawn.001 and so on for more), then reimport"),
        );
    }
    if let Err(e) = scene.lights() {
        out.push(
            Diagnostic::error("check.map.light", format!("{e:#}"))
                .at(&scene_at)
                .hint("a light's bri_light_type is omni, spot, strobe, pulse, pulse2, flicker or runway, its radius is more than bri_inner, and its blinking settings are as docs/modding/maps.md lists"),
        );
    }
    // Every model the scene places, its collision, and every texture.
    let assets = index["assets"].as_object();
    let textures = index["textures"].as_object();
    for node in scene
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, Kind::StaticModel))
    {
        let Some(asset) = node.asset.as_deref() else {
            out.push(
                Diagnostic::error(
                    "check.map",
                    format!("model node {} names no model", node.name),
                )
                .at(&scene_at),
            );
            continue;
        };
        let Some(model_file) = assets.and_then(|a| a.get(asset)).and_then(|f| f.as_str()) else {
            out.push(
                Diagnostic::error(
                    "check.map",
                    format!("model {asset} is not in bundle.json's assets"),
                )
                .at(at)
                .hint(GUIDE),
            );
            continue;
        };
        let shape = file(model_file, MAP_GEOMETRY_LIMIT)
            .and_then(|p| bri_files::read_file_bounded(&p, MAP_GEOMETRY_LIMIT).ok())
            .and_then(|b| bri_gltf::read_model(&b).ok());
        let Some(shape) = shape else {
            out.push(
                Diagnostic::error(
                    "check.map",
                    format!("model {model_file} is missing or does not read"),
                )
                .at(at)
                .hint(GUIDE),
            );
            continue;
        };
        if !shape.details.iter().any(|d| d.collision) {
            out.push(
                Diagnostic::warning("check.map", format!("model {model_file} has no collision: players fall through it"))
                    .at(at)
                    .hint("name the meshes players stand on col_..., or leave out col_ meshes so everything drawn is solid, then reimport"),
            );
        }
    }
    for binding in index["bindings"].as_array().into_iter().flatten() {
        let Some(texture) = binding["texture"].as_str() else {
            continue;
        };
        // The binding names the file the game reads; `textures` maps a
        // converted map's original texture paths to those files.
        let found = file(texture, INDEX_LIMIT).or_else(|| {
            textures
                .and_then(|t| t.get(texture))
                .and_then(|f| f.as_str())
                .and_then(|name| file(name, INDEX_LIMIT))
        });
        if found.is_none() {
            out.push(
                Diagnostic::error(
                    "check.map",
                    format!("texture {texture} is missing beside bundle.json"),
                )
                .at(at)
                .hint(GUIDE),
            );
        }
    }
    out
}

#[cfg(test)]
mod map_tests {
    use super::map_problems;

    fn write(dir: &std::path::Path, scene: serde_json::Value) -> std::path::PathBuf {
        std::fs::write(
            dir.join("m.scene.json"),
            serde_json::to_vec(&scene).unwrap(),
        )
        .unwrap();
        let bundle = dir.join("bundle.json");
        std::fs::write(
            &bundle,
            serde_json::to_vec(&serde_json::json!({
                "schema_version": 1,
                "maps": [{ "id": "a:map/m", "name": "M", "file": "m.scene.json" }],
                "assets": { "a:map/m/model": "m.shape.json" },
                "textures": {},
                "bindings": [{ "asset": "a:map/m/model", "shape_material": 0, "skin": "", "texture": "wood.png" }],
            }))
            .unwrap(),
        )
        .unwrap();
        bundle
    }
    fn node(kind: &str, asset: Option<&str>, properties: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "name": kind, "parent": null, "kind": kind,
            "transform": [1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 0.0,0.0,0.0,1.0],
            "asset": asset, "properties": properties })
    }

    #[test]
    fn map_problems_name_what_to_fix() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = write(
            dir.path(),
            serde_json::json!({ "schema_version": 1, "id": "a:map/m", "name": "M", "nodes": [
                node("static_model", Some("a:map/m/model"), serde_json::json!({})),
                node("light", None, serde_json::json!({ "type": "disco" })),
            ] }),
        );
        let found = map_problems(&bundle, "a:map/m", "a/map/bundle.json");
        let text: Vec<String> = found
            .iter()
            .map(|d| format!("{} {}", d.message, d.hint.clone().unwrap_or_default()))
            .collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        assert!(
            has("no spawn point") && has("Empty named spawn"),
            "{text:#?}"
        );
        assert!(has("disco"), "{text:#?}");
        assert!(has("m.shape.json is missing"), "{text:#?}");
        assert!(has("texture wood.png is missing"), "{text:#?}");
    }
}

#[cfg(test)]
mod confined_read_tests {
    use super::*;
    #[test]
    fn native_read_refuses_escape_oversize_and_nonfiles() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("package");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(temp.path().join("outside.json"), b"{}").unwrap();
        std::fs::write(root.join("valid.json"), b"{}").unwrap();
        assert_eq!(read(&root, "valid.json", 2).unwrap(), b"{}");
        assert!(read(&root, "valid.json", 1).is_err());
        assert!(read(&root, "../outside.json", 2).is_err());
        assert!(read(&root, "valid.json:stream", 2).is_err());
        assert!(read(&root, "NUL.json", 2).is_err());
        assert!(read_optional(&root, "missing.json", 2).unwrap().is_none());
        std::fs::create_dir(root.join("dir")).unwrap();
        assert!(read_optional(&root, "dir", 2).is_err());
        std::fs::File::create(root.join("assets.json"))
            .unwrap()
            .set_len(INDEX_LIMIT + 1)
            .unwrap();
        assert!(read(&root, "assets.json", INDEX_LIMIT).is_err());
    }
}
