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

/// Every shipped kart carries the pack's handling tuning (see the
/// provenance notes in package.json and the sweeps in
/// speedkart_traction.rs): the steering lock narrows with speed so a
/// fast kart held at full lock grips instead of sliding its front tyres
/// straight; the brake pedal keeps a braking wheel's spin near its
/// rolling speed so braking into a corner still turns the kart; and the
/// wing presses the tyres down with the square of the ground speed so a
/// ramp landing keeps its grip. The values are the sweeps' winners, not
/// round numbers: 0.8 is the no-slide lock that keeps its mid-speed
/// bite (0.6 turned 44°/s at full lock from 19 m/s against 54°/s here
/// and 65°/s unlocked — playtested as hard to turn), 0.95 sits where
/// the kart's stiff tyres stop saturating the friction circle, and 2
/// is where the kart's slip ticks bottom out (4 buys nothing more).
#[test]
fn the_shipped_speedkart_karts_keep_their_tuned_handling() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        assert_eq!(
            d.steering.speed_lock, 0.8,
            "{}'s steering lock has drifted off the no-slide tuning",
            d.id
        );
        assert_eq!(
            d.brake_assist, 0.95,
            "{} no longer keeps its braking wheels rolling",
            d.id
        );
        assert_eq!(
            d.downforce, 2.,
            "{}'s wing has drifted off the tuning",
            d.id
        );
    }
}

/// Every shipped kart shows its skids, the drift presentation the
/// playtest asked for: the pack's squeal loops at the kart while a tyre
/// slides, a pack-authored skid puff - the base game's chunk-tyred tyre
/// dust at smaller sizes, where the playtest found the tyre emitter's
/// puffs read as smoke - kicks up at each sliding wheel's contact, and
/// dark streaks mark the ground beneath, their marks overlapping into
/// one streak rather than a row of dots (see the provenance notes in
/// package.json). All of it stays cosmetic: every client derives the
/// slide from the vehicle's presented motion, with nothing riding on
/// the wire.
#[test]
fn the_shipped_speedkart_karts_show_their_skids() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        let skid = d
            .skid
            .as_ref()
            .unwrap_or_else(|| panic!("{} does not skid at all", d.id));
        assert_eq!(
            skid.sound.as_deref(),
            Some("speedkart-karts:speedkartskidsound"),
            "{} no longer squeals with the pack's skid sound",
            d.id
        );
        assert_eq!(
            skid.emitter.as_deref(),
            Some("speedkart-karts:emitter/skidpuff"),
            "{} no longer puffs at its sliding tyres",
            d.id
        );
        assert!(
            d.effects
                .emitters
                .iter()
                .any(|e| Some(e.id.as_str()) == skid.emitter.as_deref()),
            "{}'s skid emitter is no longer one of its own effects",
            d.id
        );
        assert!(
            skid.streaks.is_some(),
            "{} no longer streaks the ground beneath it",
            d.id
        );
        let streaks = skid.streaks.as_ref().unwrap();
        assert!(
            streaks.spacing < streaks.size,
            "{}'s streak marks no longer overlap into one streak",
            d.id
        );
        skid.validate().expect("the kart's skid validates");
    }
}
