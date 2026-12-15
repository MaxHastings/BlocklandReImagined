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
    // Same incline with a longer straight after the landing.
    Long(f32),
    Short(f32),
    Catch(f32),
    Drop(f32),
}

impl Jump {
    pub fn gap(self) -> f32 {
        match self {
            Self::Ramp(gap)
            | Self::Long(gap)
            | Self::Short(gap)
            | Self::Catch(gap)
            | Self::Drop(gap) => gap,
        }
    }

    fn approach(self) -> f32 {
        match self {
            Self::Ramp(_) | Self::Long(_) | Self::Catch(_) => 8.,
            Self::Short(_) => 10.,
            Self::Drop(_) => 12.,
        }
    }

    pub fn driver(self) -> Vec3 {
        Vec3::new(X - 7., self.approach() + 0.05, 88.)
    }
}

/// Install the vehicle pack and mode before joining, then load these bricks
/// together. The launch lip stays at Y=12, Z=0 on each approach.
/// The receiving road starts at Z=-gap and levels out at Y=8.
pub fn course(kind: &str, jump: Jump) -> (Arena, Vec<Brick>) {
    let gap = jump.gap();
    assert!(gap.is_finite() && gap > 0.);
    let run = if matches!(jump, Jump::Short(_)) {
        4
    } else {
        16
    };
    let deck = definition(DECK, [48, 192], 5, Special::None, true);
    let mut ramp = definition(RAMP, [48, run * 2], 25, Special::None, true);
    let run = run as f32;
    // The top meets the approach flush, including the four-unit ramp.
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
    let mut bricks = vec![
        brick(DECK, Vec3::new(X, jump.approach() - 0.5, run + 48.)),
        brick(RAMP, Vec3::new(X, 9.5, run * 0.5)),
        bay,
    ];
    let mut start = -gap;
    if matches!(jump, Jump::Catch(_)) {
        // Reuse the incline four units lower. The approaching wheels
        // touch this surface before the road levels out.
        bricks.push(brick(RAMP, Vec3::new(X, 5.5, start - run * 0.5)));
        start -= run;
    }
    bricks.push(brick(DECK, Vec3::new(X, 7.5, start - 48.)));
    (arena, bricks)
}
