//! Solid bricks share one collider per chunk; every hit and contact still
//! names its own brick, and edits rebuild only the chunk they touch.
use bri_content::{
    brick::Brick as Mesh,
    collision::{CollisionBody, Part},
};
use bri_sim::{
    chunks::{CHUNK_SIZE, is_chunk},
    definitions::{Definition, Definitions},
    simulation::Simulation,
};
use bri_world::{Brick, ContentRef, World};
use rapier3d::prelude::*;

fn definitions() -> Definitions {
    let mesh = Mesh {
        schema_version: 1,
        id: "cube".into(),
        footprint_studs: [2, 2],
        height_plates: 3,
        attachment_rows: vec!["bb".into(), "bb".into()],
        collision_boxes: vec![],
        needs_external_collision: false,
        coverage: None,
        quads: vec![],
    };
    let collision = CollisionBody {
        id: "cube".into(),
        parts: vec![Part::Box {
            center: [0.0; 3],
            size: [1.0, 0.6, 1.0],
        }],
    };
    let shape = bri_physics::content::collider(&collision)
        .unwrap()
        .build()
        .shared_shape()
        .clone();
    Definitions {
        entries: [(
            "cube".into(),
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

fn brick(x: f32, colliding: bool) -> Brick {
    let mut brick = Brick::new(ContentRef::Resolved("cube".into()), [x, 0.3, 0.5], 1);
    brick.colliding = colliding;
    brick
}

/// Cast straight down at `x`; the brick the physics world says it hit.
fn brick_below(simulation: &Simulation, x: f32) -> Option<u64> {
    let ray = Ray::new(Vector::new(x, 5.0, 0.5), Vector::new(0.0, -1.0, 0.0));
    let (handle, hit) = simulation
        .physics
        .query_pipeline_with_filter(QueryFilter::default().exclude_sensors())
        .cast_ray_and_get_normal(&ray, 10.0, true)?;
    let tag = simulation.physics.colliders[handle].user_data;
    if is_chunk(tag) {
        simulation.chunks().part_brick(tag, hit.subshape as usize)
    } else {
        u64::try_from(tag).ok()
    }
}

#[test]
fn solid_bricks_share_a_chunk_and_hits_name_their_brick() {
    let mut world = World::new("chunks".into(), "native".into(), vec![[1.0; 4]]);
    // Two solid bricks in one chunk, a non-colliding one, and a solid one
    // in the next chunk along x.
    world.bricks.insert(1, brick(0.5, true));
    world.bricks.insert(2, brick(2.5, true));
    world.bricks.insert(3, brick(4.5, false));
    world.bricks.insert(4, brick(CHUNK_SIZE + 0.5, true));
    world.next_brick_id = 5;
    let mut simulation = Simulation::new(world, definitions(), vec![]).unwrap();
    // Two chunk colliders and one sensor collider of its own.
    assert_eq!(simulation.chunks().len(), 2);
    assert_eq!(simulation.physics.colliders.len(), 3);
    assert_eq!(brick_below(&simulation, 0.5), Some(1));
    assert_eq!(brick_below(&simulation, 2.5), Some(2));
    assert_eq!(brick_below(&simulation, 4.5), None, "sensors are not solid");
    assert_eq!(brick_below(&simulation, CHUNK_SIZE + 0.5), Some(4));

    // Removing a brick rebuilds its chunk; the others keep their names.
    let admin = bri_world::authority::Actor {
        administrator: true,
        ..Default::default()
    };
    simulation.remove(&admin, 1).unwrap();
    assert_eq!(brick_below(&simulation, 0.5), None);
    assert_eq!(brick_below(&simulation, 2.5), Some(2));

    // A brick that stops colliding leaves its chunk for a sensor; one that
    // starts colliding joins its chunk.
    simulation.mutate(2, |b| b.colliding = false).unwrap();
    simulation.mutate(3, |b| b.colliding = true).unwrap();
    assert_eq!(brick_below(&simulation, 2.5), None);
    assert_eq!(brick_below(&simulation, 4.5), Some(3));
    assert_eq!(simulation.chunks().len(), 2);

    // Emptying a chunk takes its collider away.
    simulation.remove(&admin, 4).unwrap();
    assert_eq!(simulation.chunks().len(), 1);
    assert_eq!(brick_below(&simulation, CHUNK_SIZE + 0.5), None);
}

/// Counts the parts `gather` got ready-made faces for.
struct Counted<'a> {
    chunks: &'a dyn bri_motor::torque::PartTags,
    ready: std::cell::Cell<usize>,
}
impl bri_motor::torque::PartTags for Counted<'_> {
    fn part_tag(&self, collider: u128, part: usize) -> Option<u128> {
        self.chunks.part_tag(collider, part)
    }
    fn faces(&self, collider: u128, part: usize) -> Option<&bri_motor::torque::Faces> {
        let faces = self.chunks.faces(collider, part);
        self.ready
            .set(self.ready.get() + usize::from(faces.is_some()));
        faces
    }
}

/// The chunks' ready-made faces are only a shortcut: a soup gathered with
/// them is the soup the shapes themselves give, to the last bit.
#[test]
fn ready_made_faces_give_the_same_soup_as_the_shapes() {
    use bri_motor::torque::{Box3, PartTags, Soup};
    use bri_sim::testing;
    use glam::Vec3;

    /// The same bricks, without their ready-made faces.
    struct FromShapes<'a>(&'a dyn PartTags);
    impl PartTags for FromShapes<'_> {
        fn part_tag(&self, collider: u128, part: usize) -> Option<u128> {
            self.0.part_tag(collider, part)
        }
    }

    // Boxes and hulls, every quarter turn, near the origin and far from it.
    // Each with where its middle sits off the stud and plate grid.
    let kinds = [
        (testing::BRICK, Vec3::new(0.0, 0.3, 0.0)),
        (testing::PLATE, Vec3::new(0.25, 0.1, 0.25)),
        (testing::STEEP_RAMP, Vec3::new(0.0, 1.0, 0.0)),
    ];
    let mut world = World::new("faces".into(), "native".into(), vec![[1.0; 4]]);
    let centres = [Vec3::new(0.5, 0.0, 0.5), Vec3::new(4000.5, 90.0, -3000.5)];
    let mut id = 1;
    for centre in centres {
        for (row, (kind, middle)) in kinds.into_iter().enumerate() {
            for turns in 0..4u8 {
                let at = centre + middle + Vec3::new(f32::from(turns) * 3.0, 0.0, row as f32 * 3.0);
                let mut brick = Brick::new(ContentRef::Resolved(kind.into()), at.to_array(), 1);
                brick.quarter_turns = turns;
                world.bricks.insert(id, brick);
                id += 1;
            }
        }
    }
    world.next_brick_id = id;
    let simulation = Simulation::new(world, testing::definitions(), vec![]).unwrap();
    let query = simulation
        .physics
        .query_pipeline_with_filter(QueryFilter::default().exclude_sensors());

    let mut compared = 0;
    for centre in centres {
        for step in 0..40 {
            let at = centre + Vec3::new(step as f32 * 0.27, -0.1, step as f32 * 0.19);
            let region = Box3 {
                min: at - Vec3::splat(2.0),
                max: at + Vec3::splat(2.0),
            };
            let gather = |parts: &dyn PartTags| {
                let soup = Soup::gather(&query, &simulation.physics.bodies, region, at, parts);
                soup.polys
                    .iter()
                    .map(|poly| format!("{poly:?} {:?}", soup.verts(poly)))
                    .collect::<Vec<_>>()
            };
            let counted = Counted {
                chunks: simulation.chunks(),
                ready: Default::default(),
            };
            let ready = gather(&counted);
            // Or the two soups agree because nothing was ready.
            assert_eq!(counted.ready.get() > 0, !ready.is_empty(), "at {at}");
            assert_eq!(ready, gather(&FromShapes(simulation.chunks())), "at {at}");
            compared += ready.len();
        }
    }
    assert!(compared > 1000, "only {compared} polygons compared");
}
