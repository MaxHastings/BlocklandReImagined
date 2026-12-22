//! `bri_sim::surface`: floors worked out from faces agree with what the
//! physics world itself says a body would come to rest on.
use bri_sim::{
    simulation::Simulation,
    surface::{Clearance, Surface, Surfaces},
    testing,
};
use bri_world::{Brick, ContentRef, World};
use glam::Vec3;
use rapier3d::prelude::*;

const BODY: Clearance = Clearance {
    half_width: 0.3,
    height: 1.0,
    lift: 0.0,
    max_slope_cos: 0.5,
};

/// Ground (top at 0), a brick, a ramp, a ceiling slab and a wall of mesh.
fn scene() -> Simulation {
    let mut w = World::new("surface".into(), "native".into(), vec![[1.0; 4]]);
    let mut brick = |id, kind: &str, at: [f32; 3]| {
        w.bricks
            .insert(id, Brick::new(ContentRef::Resolved(kind.into()), at, 1));
    };
    brick(1, testing::BRICK, [0.5, 0.3, 0.5]);
    brick(2, testing::STEEP_RAMP, [4.0, 1.0, 0.0]);
    w.next_brick_id = 3;
    let ground = ColliderBuilder::cuboid(20.0, 0.5, 20.0).translation(Vector::new(0.0, -0.5, 0.0));
    let roof = ColliderBuilder::cuboid(1.0, 0.1, 1.0).translation(Vector::new(-4.0, 1.5, 0.0));
    let wall = ColliderBuilder::trimesh(
        vec![
            Vector::new(-8.0, 0.0, -2.0),
            Vector::new(-8.0, 0.0, 2.0),
            Vector::new(-8.0, 2.0, 2.0),
        ],
        vec![[0, 1, 2]],
    )
    .unwrap();
    Simulation::new(w, testing::definitions(), vec![ground, roof, wall]).unwrap()
}

#[test]
fn the_top_floor_is_where_a_dropped_footprint_stops() {
    let mut sim = scene();
    let world = sim.static_world();
    let mine = world.build().unwrap();
    let mut surfaces = Surfaces::new(world);
    let query = mine.physics.query_pipeline();
    // It rests on any slope, as a dropped box does.
    let body = Clearance {
        max_slope_cos: 0.1,
        ..BODY
    };
    let half = body.half_width;
    let shape = Cuboid::new(Vector::new(half, 0.01, half));
    let mut compared = 0;
    for i in 0..60 {
        for j in 0..24 {
            // Off the grid of brick edges, and clear of the roof's.
            let (x, z) = (-2.013 + i as f32 * 0.137, -1.507 + j as f32 * 0.131);
            let (_, hit) = query
                .cast_shape(
                    &Pose::translation(x, 8.0, z),
                    Vector::new(0.0, -1.0, 0.0),
                    &shape,
                    rapier3d::parry::query::ShapeCastOptions::with_max_time_of_impact(20.0),
                )
                .unwrap();
            let rest = 8.0 - hit.time_of_impact - 0.01;
            let floors = surfaces.floors(x, z, -5.0..=8.0, &body);
            let Some(top) = floors.first() else {
                panic!("nothing at {x}, {z}, physics rests at {rest}");
            };
            assert!(
                (top.y - rest).abs() < 2e-3,
                "at {x}, {z}: {} from faces, {rest} from physics",
                top.y
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 1440);
}

#[test]
fn room_lips_walls_and_surfaces() {
    let mut sim = scene();
    let mut surfaces = Surfaces::new(sim.static_world());
    let ys = |surfaces: &mut Surfaces, x, z, body: &Clearance| -> Vec<f32> {
        surfaces
            .floors(x, z, -5.0..=8.0, body)
            .iter()
            .map(|f| (f.y * 100.0).round() / 100.0)
            .collect()
    };

    // Under the roof: its top, and the ground with 1.4 of headroom.
    let floors = surfaces.floors(-4.0, 0.0, -5.0..=8.0, &BODY);
    assert_eq!(floors.len(), 2);
    assert!((floors[0].y - 1.6).abs() < 1e-3 && floors[0].headroom.is_infinite());
    assert!((floors[1].headroom - 1.4).abs() < 1e-3);
    assert_eq!(surfaces.kind(floors[1].surface), Some("default"));
    let tall = Clearance {
        height: 1.5,
        ..BODY
    };
    assert_eq!(ys(&mut surfaces, -4.0, 0.0, &tall), [1.6], "no room under");

    // Against the brick (-0.5 to 1.5 across, 0.6 high): it takes a standing
    // body's width, and one that lifts over it stands on it.
    assert_eq!(ys(&mut surfaces, -0.79, 0.5, &BODY), [0.6]);
    assert_eq!(ys(&mut surfaces, -0.81, 0.5, &BODY), [0.0]);
    let driver = Clearance { lift: 0.7, ..BODY };
    assert_eq!(ys(&mut surfaces, -0.79, 0.5, &driver), [0.6]);
    let on = surfaces.floors(0.5, 0.5, -5.0..=8.0, &BODY);
    assert_eq!(on[0].surface, Surface::Brick);
    assert_eq!(surfaces.kind(on[0].surface), Some("brick"));

    // A mesh wall with no thickness still takes the room.
    assert_eq!(ys(&mut surfaces, -7.8, 0.5, &BODY), Vec::<f32>::new());
    assert_eq!(ys(&mut surfaces, -7.6, 0.5, &BODY), [0.0]);
}

#[test]
fn a_changed_tile_is_gathered_again() {
    let mut sim = scene();
    let first = sim.static_world();
    let mut surfaces = Surfaces::new(first.clone());
    surfaces.prepare(Vec3::splat(-10.0), Vec3::splat(10.0));
    assert_eq!(surfaces.floors(0.5, 0.5, -5.0..=8.0, &BODY).len(), 1);

    let admin = bri_world::authority::Actor {
        administrator: true,
        ..Default::default()
    };
    sim.remove(&admin, 1).unwrap();
    let world = sim.static_world();
    let changes = sim.collision_changes_since(first.version());
    surfaces.update(world, changes.as_deref());
    let floors = surfaces.floors(0.5, 0.5, -5.0..=8.0, &BODY);
    assert!(
        floors[0].y.abs() < 1e-3,
        "the brick is gone: {}",
        floors[0].y
    );
}

#[test]
fn terrain_is_read_from_its_triangles() {
    use bri_content::{Terrain, TerrainLayer, terrain_field::*};
    let side = 16u32;
    let count = (side * side) as usize;
    let terrain = Terrain {
        schema_version: 1,
        id: "hills".into(),
        side,
        elevations: (0..count)
            .map(|i| ((i % 16) as f32 * 0.7).sin() + ((i / 16) as f32 * 0.45).cos())
            .collect(),
        primary_layers: vec![0; count],
        layers: vec![TerrainLayer {
            slot: 0,
            material: "test".into(),
            weights: vec![255; count],
        }],
    };
    let instance = TerrainInstance {
        schema_version: TERRAIN_INSTANCE_SCHEMA,
        node: 0,
        terrain: "hills".into(),
        square_size: 2.0,
        origin: [-16.0, 3.0, 16.0],
        repeat: true,
        repeat_source: RepeatSource::Authored,
        empty_runs: vec![],
        detail: None,
        bump: TerrainBump {
            texture: None,
            scale: 1.0,
            offset: 0.01,
            zero_scale: 8,
        },
        diagnostics: vec![],
    };
    let field = std::sync::Arc::new(TerrainField::new(terrain, &instance).unwrap());
    let w = World::new("terrain".into(), "native".into(), vec![[1.0; 4]]);
    let mut sim = Simulation::new(w, testing::definitions(), vec![]).unwrap();
    sim.attach_terrain(vec![field.clone()], vec![]).unwrap();
    let mut surfaces = Surfaces::new(sim.static_world());
    // A footprint too small to matter stands at the field's own height.
    let point = Clearance {
        half_width: 0.001,
        max_slope_cos: 0.1,
        ..BODY
    };
    for i in 0..200 {
        let (x, z) = (-30.0 + i as f32 * 0.317, -20.0 + i as f32 * 0.213);
        let floors = surfaces.floors(x, z, -10.0..=20.0, &point);
        let want = field.height(x, z).unwrap();
        assert_eq!(floors.first().map(|f| f.surface), Some(Surface::Terrain));
        assert!(
            (floors[0].y - want).abs() < 0.01,
            "at {x}, {z}: {} against {want}",
            floors[0].y
        );
    }
}
