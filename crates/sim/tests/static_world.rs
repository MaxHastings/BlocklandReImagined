//! `Simulation::static_world`: one snapshot until something fixed changes,
//! told where it changed, and a private world that meets the same scenery.
use bri_content::{
    brick::Brick as Mesh,
    collision::{CollisionBody, Part},
};
use bri_sim::{
    definitions::{Definition, Definitions},
    simulation::{Builder, Simulation},
};
use bri_world::{Brick, ContentRef, World, authority::Actor};
use rapier3d::prelude::*;
use std::sync::Arc;

fn definitions() -> Definitions {
    let mesh = Mesh {
        schema_version: 1,
        id: "plate".into(),
        footprint_studs: [2, 1],
        height_plates: 1,
        attachment_rows: vec!["bb".into()],
        collision_boxes: vec![],
        needs_external_collision: false,
        coverage: None,
        quads: vec![],
    };
    let collision = CollisionBody {
        id: "plate".into(),
        parts: vec![Part::Box {
            center: [0.0; 3],
            size: [1.0, 0.2, 0.5],
        }],
    };
    let shape = bri_physics::content::collider(&collision)
        .unwrap()
        .build()
        .shared_shape()
        .clone();
    Definitions {
        entries: [(
            "plate".into(),
            Definition {
                mesh,
                collision,
                shape,
                indestructible: false,
                terrain: false,
                special: Default::default(),
                reflection: None,
                link: None,
                glass: [0.0; 4],
                bot: None,
            },
        )]
        .into(),
    }
}

/// How far down a ray from above `(x, z)` first hits.
fn drop_onto(physics: &PhysicsWorld, x: f32, z: f32) -> Option<f32> {
    let ray = Ray::new(Vector::new(x, 10.0, z), Vector::new(0.0, -1.0, 0.0));
    let pipeline = physics.query_pipeline();
    pipeline.cast_ray(&ray, 100.0, true).map(|(_, d)| d)
}

/// A ray from 10 up that stopped on a plate's top, not on the floor.
fn on_a_plate(drop: Option<f32>) -> bool {
    drop.is_some_and(|d| (d - 9.8).abs() < 1e-3)
}

#[test]
fn a_snapshot_lasts_until_something_fixed_changes() {
    let mut w = World::new("Test".into(), "map".into(), vec![[1.0; 4]]);
    for (id, x) in [(1, 0.5), (2, 1.5), (3, 2.5)] {
        w.bricks.insert(
            id,
            Brick::new(ContentRef::Resolved("plate".into()), [x, 0.1, 0.25], 999),
        );
    }
    w.next_brick_id = 4;
    let floor = ColliderBuilder::cuboid(10.0, 0.5, 10.0).translation(Vector::new(0.0, -0.5, 0.0));
    let mut sim = Simulation::new(w, definitions(), vec![floor]).unwrap();
    let actor = Actor {
        owner: 999,
        administrator: true,
        ..Default::default()
    };

    let first = sim.static_world();
    sim.step().unwrap();
    assert!(Arc::ptr_eq(&first, &sim.static_world()), "nothing changed");
    assert_eq!(first.colliders().len(), 2, "the floor and one chunk");
    assert_eq!(
        sim.collision_changes_since(first.version()),
        Some(Vec::new())
    );

    // The private world meets the same scenery, stepped or not.
    let mine = first.build().unwrap();
    for (x, z) in [(0.5, 0.25), (2.5, 0.25), (5.0, 5.0)] {
        assert_eq!(
            drop_onto(&mine.physics, x, z),
            drop_onto(&sim.physics, x, z),
            "at {x}, {z}"
        );
    }
    assert!(on_a_plate(drop_onto(&mine.physics, 0.5, 0.25)));

    // Plant one away from the others: a new version, told where.
    let builder = Builder {
        actor: &actor,
        position: glam::Vec3::new(3.5, 1.0, 0.25),
        reach: 100.0,
    };
    let brick = Brick::new(ContentRef::Resolved("plate".into()), [3.5, 0.1, 0.25], 999);
    sim.plant(&builder, brick).unwrap();
    let second = sim.static_world();
    assert!(second.version() > first.version());
    let changes = sim.collision_changes_since(first.version()).unwrap();
    assert!(
        !changes.is_empty()
            && changes
                .iter()
                .all(|(min, max)| min.x >= 3.0 && max.x <= 4.0)
    );
    assert!(on_a_plate(drop_onto(
        &second.build().unwrap().physics,
        3.5,
        0.25
    )));

    // One brick out and one in between two snapshots: the same count, and
    // still a change.
    sim.remove(&actor, 1).unwrap();
    let brick = Brick::new(ContentRef::Resolved("plate".into()), [4.5, 0.1, 0.25], 999);
    let builder = Builder {
        position: glam::Vec3::new(4.5, 1.0, 0.25),
        ..builder
    };
    sim.plant(&builder, brick).unwrap();
    let third = sim.static_world();
    assert!(third.version() > second.version());
    let mine = third.build().unwrap();
    assert_eq!(drop_onto(&mine.physics, 0.5, 0.25), Some(10.0));
    assert!(on_a_plate(drop_onto(&mine.physics, 4.5, 0.25)));

    // A map collider switched off leaves the snapshot, told where.
    sim.set_map_colliders(0..1, false).unwrap();
    let fourth = sim.static_world();
    assert_eq!(fourth.colliders().len(), third.colliders().len() - 1);
    assert!(
        !sim.collision_changes_since(third.version())
            .unwrap()
            .is_empty()
    );
}

/// A door bots walk through swinging or vanishing must not empty their
/// routes, and must still reach whoever holds a snapshot.
#[test]
fn a_door_bots_walk_through_is_news_to_the_snapshot_only() {
    let w = World::new("Test".into(), "map".into(), vec![[1.0; 4]]);
    let door = ColliderBuilder::cuboid(0.5, 1.0, 0.1).translation(Vector::new(0.0, 1.0, 0.0));
    let mut sim = Simulation::new(w, definitions(), vec![door]).unwrap();
    sim.set_bot_passable(0..1, true);
    sim.track_collision_changes(true);
    let first = sim.static_world();

    sim.move_map_colliders(0..1, Pose::translation(3.0, 1.0, 0.0));
    let moved = sim.static_world();
    assert!(moved.version() > first.version());
    let changes = sim.collision_changes_since(first.version()).unwrap();
    assert!(!changes.is_empty(), "the snapshot is told of the swing");

    sim.set_map_colliders(0..1, false).unwrap();
    assert!(sim.static_world().colliders().is_empty());
    assert!(
        !sim.collision_changes_since(moved.version())
            .unwrap()
            .is_empty()
    );
    assert!(sim.take_collision_changes().is_empty(), "walkers are not");

    // A solid one is news to both.
    sim.set_bot_passable(0..1, false);
    sim.take_collision_changes();
    sim.set_map_colliders(0..1, true).unwrap();
    assert!(!sim.take_collision_changes().is_empty());
}
