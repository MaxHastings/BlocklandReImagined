//! Image `rotation`/`eyeRotation` written as `eulerToMatrix("x y z")`.
//!
//! The pack stores image rotations as Euler degrees for Torque's
//! `MatrixF(EulerF)` (`m_matF_set_euler`), which the client composes as
//! Ry(-y)·Rx(-x)·Rz(-z). That is right for a literal axis-angle such as
//! HateImage's `"1 0 0 -90"`, which the importer lowers to one axis. But
//! v20's `eulerToMatrix` goes through `MatrixCreateFromEuler`, which builds
//! `QuatF(EulerF)` and returns its axis-angle; `TypeMatrixRotation` turns
//! that back into a matrix through the same quaternion. The result is the
//! transpose, Rz(z)·Rx(x)·Ry(y) (TGE lineage: OpenMBG `mathTypes.cc`
//! `MatrixCreateFromEuler`, `mQuat.cc` `QuatF::set(EulerF)`). Skis were held
//! sideways and every other two-axis or signed one-axis `eulerToMatrix`
//! image was mirrored.
use crate::{Definition, Pack};
use glam::{Mat3, Quat};
use std::collections::BTreeMap;

/// Degrees in the pack's Euler convention for `eulerToMatrix(degrees)`.
pub fn euler_to_matrix(degrees: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = degrees.map(f32::to_radians);
    // Source space (z up): Rz(z)·Rx(x)·Ry(y).
    from_source(Mat3::from_quat(
        Quat::from_rotation_z(z) * Quat::from_rotation_x(x) * Quat::from_rotation_y(y),
    ))
}

/// Degrees in the pack's Euler convention for a literal axis-angle
/// rotation `"x y z degrees"` (`TypeMatrixRotation`, the axis normalized).
/// Torque's matrices turn the other way from glam's, so a one-axis turn
/// keeps its angle: `"1 0 0 10"` is `[10, 0, 0]`. `None` for a zero axis.
pub fn axis_angle(axis: [f32; 3], degrees: f32) -> Option<[f32; 3]> {
    let axis = glam::Vec3::from(axis);
    let length = axis.length();
    (length > 1e-6 && length.is_finite() && degrees.is_finite())
        .then(|| from_source(Mat3::from_axis_angle(axis / length, -degrees.to_radians())))
}

/// A rotation in source space written in the pack's Euler degrees.
fn from_source(r: Mat3) -> [f32; 3] {
    let m = |row: usize, col: usize| r.col(col)[row];
    // Write it as Ry(a)·Rx(b)·Rz(c); the pack's order is Ry(-y')·Rx(-x')·Rz(-z').
    let b = (-m(1, 2)).atan2(m(1, 0).hypot(m(1, 1)));
    // Pitched straight up or down, yaw and roll share an axis: roll 0.
    let (a, c) = if m(1, 2).abs() < 0.9999 {
        (m(0, 2).atan2(m(2, 2)), m(1, 0).atan2(m(1, 1)))
    } else {
        ((-m(2, 0)).atan2(m(0, 0)), 0.0)
    };
    [-b, -a, -c].map(|v| {
        let d = v.to_degrees();
        // Keep exact zeros tidy for readers of the pack.
        if d.abs() < 1e-4 { 0.0 } else { d }
    })
}

/// A borrowed name index for one pack's image-rotation inheritance.
/// Build it once when correcting a set of images, so each lookup only
/// follows that image's ancestors rather than indexing the whole pack.
pub struct RotationLookup<'a> {
    by_name: BTreeMap<String, &'a Definition>,
}

impl<'a> RotationLookup<'a> {
    pub fn new(pack: &'a Pack) -> Self {
        Self::from_definitions(&pack.definitions)
    }

    fn from_definitions(definitions: &'a [Definition]) -> Self {
        Self {
            by_name: definitions
                .iter()
                .map(|d| (d.name.to_ascii_lowercase(), d))
                .collect(),
        }
    }

    /// Whether the image's literal field (with inheritance) is an
    /// eulerToMatrix call.
    pub fn is_euler_to_matrix(&self, image: &str, field: &str) -> bool {
        let mut at = self.by_name.get(&image.to_ascii_lowercase()).copied();
        let field = field.to_ascii_lowercase();
        for _ in 0..16 {
            let Some(d) = at else { return false };
            if let Some(v) = d.fields.get(&field) {
                return v.to_ascii_lowercase().contains("eulertomatrix");
            }
            at = d
                .parent
                .as_ref()
                .and_then(|p| self.by_name.get(&p.to_ascii_lowercase()).copied());
        }
        false
    }
}

/// Whether one image's literal field (with inheritance) is an
/// eulerToMatrix call.
pub fn is_euler_to_matrix(pack: &Pack, image: &str, field: &str) -> bool {
    RotationLookup::new(pack).is_euler_to_matrix(image, field)
}

/// Correct every image whose rotation is an eulerToMatrix call.
pub fn correct_image_rotations(pack: &mut Pack) {
    let lookup = RotationLookup::from_definitions(&pack.definitions);
    for image in pack.images.values_mut() {
        if lookup.is_euler_to_matrix(&image.name, "rotation") {
            image.source_rotation_degrees = euler_to_matrix(image.source_rotation_degrees);
        }
    }
}

/// Pack degrees as a native rotation: the engine-family Euler composition
/// Ry(-y)·Rx(-x)·Rz(-z), then the native basis. Recovered v20 eulerToMatrix
/// calls MatrixCreateFromEuler. The matrix convention is corroborated by
/// pinned OpenMBG m_matF_set_euler_C, not a v20 engine build.
pub fn native(degrees: [f32; 3]) -> Quat {
    let source = Quat::from_rotation_y(-degrees[1].to_radians())
        * Quat::from_rotation_x(-degrees[0].to_radians())
        * Quat::from_rotation_z(-degrees[2].to_radians());
    let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    (basis * source * basis.conjugate()).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    // The pre-index implementation, retained only for the matched benchmark.
    fn old_check(pack: &Pack, image: &str, field: &str) -> bool {
        let by_name: BTreeMap<String, &Definition> = pack
            .definitions
            .iter()
            .map(|d| (d.name.to_ascii_lowercase(), d))
            .collect();
        let mut at = by_name.get(&image.to_ascii_lowercase()).copied();
        for _ in 0..16 {
            let Some(d) = at else { return false };
            if let Some(v) = d.fields.get(&field.to_ascii_lowercase()) {
                return v.to_ascii_lowercase().contains("eulertomatrix");
            }
            at = d
                .parent
                .as_ref()
                .and_then(|p| by_name.get(&p.to_ascii_lowercase()).copied());
        }
        false
    }
    fn old_correct(pack: &mut Pack) {
        let fixes: Vec<_> = pack
            .images
            .iter()
            .filter(|(_, i)| old_check(pack, &i.name, "rotation"))
            .map(|(id, i)| (id.clone(), euler_to_matrix(i.source_rotation_degrees)))
            .collect();
        for (id, degrees) in fixes {
            if let Some(image) = pack.images.get_mut(&id) {
                image.source_rotation_degrees = degrees;
            }
        }
    }

    #[test]
    fn shared_rotation_lookup_preserves_inheritance_case_and_overrides() {
        let make = |name: &str, parent: Option<&str>, fields: &[(&str, &str)]| Definition {
            name: name.into(),
            class: "ShapeBaseImageData".into(),
            parent: parent.map(str::to_owned),
            source: crate::Evidence {
                path: "fixture".into(),
                sha256: String::new(),
                line: 1,
            },
            fields: fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let pack = Pack {
            definitions: vec![
                make(
                    "Parent",
                    None,
                    &[
                        ("rotation", "eulerToMatrix(1 2 3)"),
                        ("eyerotation", "1 0 0 90"),
                    ],
                ),
                make(
                    "Child",
                    Some("PARENT"),
                    &[("eyerotation", "EULERTOMATRIX(1 2 3)")],
                ),
                make("Literal", Some("parent"), &[("rotation", "1 0 0 90")]),
            ],
            ..Pack::default()
        };
        let lookup = RotationLookup::new(&pack);
        assert!(lookup.is_euler_to_matrix("CHILD", "Rotation"));
        assert!(lookup.is_euler_to_matrix("child", "eyeRotation"));
        assert!(!lookup.is_euler_to_matrix("Literal", "rotation"));
        assert!(!lookup.is_euler_to_matrix("parent", "eyeRotation"));
        assert!(!lookup.is_euler_to_matrix("NoSuchImage", "rotation"));
    }

    /// Real merged pack, same inputs and only the correction work timed.
    #[test]
    #[ignore = "requires converted v20 and enabled Add-On content"]
    fn authored_image_rotation_index_benchmark() {
        use std::time::Instant;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let pack = crate::testing::content(&root);
        assert!(!pack.images.is_empty() && !pack.definitions.is_empty());
        let mut old = Vec::new();
        let mut new = Vec::new();
        let mut old_both = Vec::new();
        let mut new_both = Vec::new();
        // This mirrors the item presentation call site: one rotation plus
        // one eyeRotation test and conversion per original image.
        let both = |optimized: bool| {
            let lookup = optimized.then(|| RotationLookup::new(&pack));
            pack.images
                .values()
                .map(|image| {
                    let check = |field| match &lookup {
                        Some(index) => index.is_euler_to_matrix(&image.name, field),
                        None => old_check(&pack, &image.name, field),
                    };
                    let turn = |field, degrees| {
                        let corrected = if check(field) {
                            euler_to_matrix(degrees)
                        } else {
                            degrees
                        };
                        corrected.map(f32::to_bits)
                    };
                    [
                        turn("rotation", image.source_rotation_degrees),
                        turn("eyeRotation", image.eye_rotation),
                    ]
                })
                .collect::<Vec<_>>()
        };
        for round in 0..7 {
            let mut baseline = pack.clone();
            let mut candidate = pack.clone();
            let mut results = [Vec::new(), Vec::new()];
            for optimized in [round % 2 != 0, round % 2 == 0] {
                let start = Instant::now();
                if optimized {
                    correct_image_rotations(&mut candidate);
                    new.push(start.elapsed());
                } else {
                    old_correct(&mut baseline);
                    old.push(start.elapsed());
                }
                let start = Instant::now();
                results[optimized as usize] = both(optimized);
                if optimized {
                    new_both.push(start.elapsed());
                } else {
                    old_both.push(start.elapsed());
                }
            }
            assert_eq!(results[0], results[1], "both presentation fields");
            assert_eq!(
                serde_json::to_vec(&baseline.images).unwrap(),
                serde_json::to_vec(&candidate.images).unwrap(),
                "full image map"
            );
            for (id, before) in &baseline.images {
                assert_eq!(
                    before.source_rotation_degrees.map(f32::to_bits),
                    candidate.images[id]
                        .source_rotation_degrees
                        .map(f32::to_bits)
                );
            }
        }
        let report = |label,
                      baseline: &mut Vec<std::time::Duration>,
                      candidate: &mut Vec<std::time::Duration>| {
            println!("{label}: baseline {baseline:?}; candidate {candidate:?}");
            baseline.sort_unstable();
            candidate.sort_unstable();
            println!("{label}: median {:?} -> {:?}", baseline[3], candidate[3]);
        };
        println!(
            "authored pack: {} images, {} definitions",
            pack.images.len(),
            pack.definitions.len()
        );
        report("ActorEffects rotation correction", &mut old, &mut new);
        report(
            "Item presentation rotation and eyeRotation",
            &mut old_both,
            &mut new_both,
        );
    }

    /// The client's composition of pack degrees ([`native`] before its
    /// basis change).
    fn pack_rotation(d: [f32; 3]) -> Quat {
        let [x, y, z] = d.map(f32::to_radians);
        Quat::from_rotation_y(-y) * Quat::from_rotation_x(-x) * Quat::from_rotation_z(-z)
    }
    fn same(a: Quat, b: Quat) -> bool {
        a.dot(b).abs() > 0.9999
    }
    #[test]
    fn converted_degrees_compose_to_the_quaternion_path_matrix() {
        for d in [
            [-90.0, 90.0, 0.0],
            [90.0, -90.0, 0.0],
            [0.0, 35.0, 90.0],
            [90.0, 180.0, 0.0],
            [0.0, 0.0, 10.0],
            [90.0, 0.0, 0.0],
            [0.0, -90.0, 0.0],
            [12.0, -40.0, 75.0],
        ] {
            let [x, y, z] = d.map(f32::to_radians);
            let want =
                Quat::from_rotation_z(z) * Quat::from_rotation_x(x) * Quat::from_rotation_y(y);
            assert!(same(pack_rotation(euler_to_matrix(d)), want), "{d:?}");
        }
    }
    #[test]
    fn one_axis_turns_are_mirrored_and_half_turns_kept() {
        assert_eq!(euler_to_matrix([0.0, 0.0, 10.0]), [0.0, 0.0, -10.0]);
        assert_eq!(euler_to_matrix([90.0, 0.0, 0.0]), [-90.0, 0.0, 0.0]);
        assert!(same(
            pack_rotation(euler_to_matrix([0.0, 180.0, 0.0])),
            pack_rotation([0.0, 180.0, 0.0])
        ));
    }
    #[test]
    fn a_literal_axis_angle_turns_about_its_axis() {
        // One axis keeps its angle, as the importer always wrote it.
        for (axis, want) in [
            ([1.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 30.0, 0.0]),
            ([0.0, 0.0, -1.0], [0.0, 0.0, -30.0]),
        ] {
            let got = axis_angle(axis, 30.0).unwrap();
            assert!(
                same(pack_rotation(got), pack_rotation(want)),
                "{axis:?}: {got:?}"
            );
        }
        // Any other axis turns about itself, the other way from glam's.
        let axis = glam::Vec3::new(1.0, 2.0, -0.5);
        let q = pack_rotation(axis_angle(axis.to_array(), 40.0).unwrap());
        assert!(same(
            q,
            Quat::from_axis_angle(axis.normalize(), -40f32.to_radians())
        ));
        assert!(axis_angle([0.0; 3], 10.0).is_none());
    }
    #[test]
    fn skis_point_down_in_the_hand_not_sideways() {
        // ski.dts lies along +Y (source). v20 holds it pointing down.
        let q = pack_rotation(euler_to_matrix([-90.0, 90.0, 0.0]));
        let along = q * glam::Vec3::Y;
        assert!((along - glam::Vec3::NEG_Z).length() < 1e-4, "{along}");
    }
}
