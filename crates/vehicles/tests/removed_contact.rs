//! A vehicle removed while another is shoving against it.

use bri_vehicles::testing::{CAR, pack};
use bri_vehicles::*;
use rapier3d::prelude::*;

#[test]
fn removing_the_hull_a_driver_is_shoving_does_not_crash_the_next_tick() {
    let mut v = VehiclesWorld::new(pack()).unwrap();
    let mut w = bri_physics::new_world();
    w.insert(
        RigidBodyBuilder::fixed().translation(glam::Vec3::new(0., -0.5, 0.)),
        ColliderBuilder::cuboid(200., 0.5, 200.),
    );
    let car = v.definition(CAR).unwrap().clone();
    let length = car.bounds_max[2] - car.bounds_min[2];
    for (id, z) in [(1, 0.), (2, -length + 0.2)] {
        v.spawn(
            &mut w,
            Spawn {
                id: VehicleId(id),
                owner: OwnerId(10),
                definition: CAR.into(),
                transform: Transform {
                    position: [0., 1., z],
                    ..Default::default()
                },
                spawn_id: None,
                respawn_ticks: None,
                scale: 1.,
            },
        )
        .unwrap();
    }
    w.detect_collisions(&(), &());
    let seat = v.seat_position(&w, VehicleId(1), 0).unwrap();
    v.mount(
        &w,
        VehicleId(1),
        0,
        Occupant {
            id: OccupantId(20),
            owner: OwnerId(10),
            body: [1.25, 2.65],
        },
        seat,
    )
    .unwrap();
    v.set_controls(
        OwnerId(10),
        OccupantId(20),
        Controls {
            throttle: 1.,
            ..Default::default()
        },
    )
    .unwrap();
    for _ in 0..3 {
        v.pre_step(&mut w, &[]).unwrap();
        w.step();
        v.post_step(&mut w).unwrap();
    }
    v.remove(&mut w, VehicleId(2)).unwrap();
    v.pre_step(&mut w, &[]).unwrap();
}
