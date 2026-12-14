/// The SpeedKart karts the game ships must load, and every one of them
/// keeps its V21 handling: the horn on the trigger, the inverted pitch lean
/// (push the mouse away to dive) and strafe-key turn roll.
#[test]
fn the_shipped_speedkart_karts_load_with_their_v21_controls() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    assert_eq!(pack.definitions.len(), 15);
    for d in &pack.definitions {
        assert_eq!(d.pitch_force, -1000., "{} pitches the wrong way", d.id);
        assert!(d.horn_sound.is_some(), "{} has no horn sound", d.id);
        assert!(
            d.steering.strafe_roll,
            "{} does not roll into its turns",
            d.id
        );
    }
}

/// Every shipped kart's springs resist rebound: the pack's native
/// addition to the V21 Add-On's suspension. Without it Torque's
/// rebound-free damper lets a ramp-base crease launch the kart
/// airborne to pogo back up the ramp (see speedkart_traction.rs). The
/// value sits below the compression damping on purpose: the rebound
/// phase subtracts wheel load while the springs extend, and at the
/// compression damping's 900 that subtraction collapsed the springs to
/// full bottom-out under acceleration and climbing, leaving the karts
/// dead on their bumps down steep faces and through loops.
#[test]
fn the_shipped_speedkart_karts_springs_resist_rebound() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        for w in &d.wheels {
            assert_eq!(
                w.rebound_damping, 450.,
                "{}'s spring drifted off the crease-and-travel compromise",
                d.id
            );
            assert!(
                w.rebound_damping < w.damping,
                "{}'s rebound collapses the springs under climb load",
                d.id
            );
        }
    }
}

/// Every shipped kart brakes when the throttle is pulled against the way
/// it rolls: the pack's second native addition, so reversing with the
/// wheel held stops the kart and turns it instead of plowing it forward
/// through a wrong-way yaw until a rear tyre lets go (see
/// speedkart_traction.rs).
#[test]
fn the_shipped_speedkart_karts_brake_on_reversed_throttle() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        assert!(
            d.throttle_brakes,
            "{} plows on when the driver reverses into a turn",
            d.id
        );
    }
}
