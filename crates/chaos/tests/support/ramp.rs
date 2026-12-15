//! Raised road for a physical jump toward -Z. The arena floor stays at Y=0,
//! so a kart that misses can pass underneath the receiving deck.
use crate::gauntlet::{Arena, brick, spawner};
use bri_content::collision::Part;
use bri_sim::{definitions::Special, testing::definition};
use bri_world::Brick;
use glam::Vec3;

const DECK: &str = "road-test:brick/deck";
const RAMP: &str = "road-test:brick/ramp";
// Clear the synthetic map's walls and pillar.
const X: f32 = -40.;

#[derive(Clone, Copy)]
pub enum Jump {
    Ramp(f32),
    Drop(f32),
}

impl Jump {
    pub fn gap(self) -> f32 {
        match self {
            Self::Ramp(gap) | Self::Drop(gap) => gap,
        }
    }

    fn approach(self) -> f32 {
        match self {
            Self::Ramp(_) => 8.,
            Self::Drop(_) => 12.,
        }
    }

    pub fn driver(self) -> Vec3 {
        Vec3::new(X - 7., self.approach() + 0.05, 88.)
    }
}

/// Install the vehicle pack and mode before joining, then load these bricks
/// together. The launch lip stays at Y=12, Z=0 for both approaches.
/// The landing starts at Y=8, Z=-gap.
pub fn course(kind: &str, jump: Jump) -> (Arena, Vec<Brick>) {
    let gap = jump.gap();
    assert!(gap.is_finite() && gap > 0.);
    let deck = definition(DECK, [48, 160], 5, Special::None, true);
    let mut ramp = definition(RAMP, [48, 32], 25, Special::None, true);
    // The top meets the approach flush at Y=8 (ramp) or Y=12 (flat).
    let hull = bri_content::testing::cuboid(
        Vec3::ZERO,
        ramp.mesh.half_size(),
        bri_content::testing::plain(0),
    );
    let mut vertices = hull.positions;
    for [_, y, z] in &mut vertices {
        if *y > 0. && *z > 0. {
            *y -= 12. - jump.approach();
        }
    }
    ramp.collision.parts = vec![Part::Convex {
        label: "launch".into(),
        vertices,
        triangles: hull
            .primitives
            .into_iter()
            .flat_map(|p| p.triangles)
            .collect(),
    }];
    ramp.shape = bri_physics::content::collider(&ramp.collision)
        .unwrap()
        .build()
        .shared_shape()
        .clone();
    let arena = Arena::with_definitions(vec![deck, ramp], &[], &[], &[kind]);
    let mut bay = spawner(kind, Vec3::new(X, jump.approach() + 0.1, 88.));
    bay.colliding = false;
    let bricks = vec![
        brick(DECK, Vec3::new(X, jump.approach() - 0.5, 56.)),
        brick(RAMP, Vec3::new(X, 9.5, 8.)),
        brick(DECK, Vec3::new(X, 7.5, -gap - 40.)),
        bay,
    ];
    (arena, bricks)
}
