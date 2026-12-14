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
/// straight; the brake pedal locks - no assist, and enough force to
/// spend the tyres' grip - after playtesting twice found otherwise:
/// the 0.95 floor braked like a decelerator and never locked, and
/// dropping it alone left 3200 short of the grip's edge (the wheels
/// held 92% of rolling through a 1.16 s smooth stop from 31.8 m/s,
/// against 12800's locking 0.33 s with spin reaching 0); and the wing
/// presses the tyres down with the square of the ground speed so a
/// ramp landing keeps its grip. The values are the sweeps' winners,
/// not round numbers: 0.8 is the no-slide lock that keeps its
/// mid-speed bite (0.6 turned 44°/s at full lock from 19 m/s against
/// 54°/s here and 65°/s unlocked — playtested as hard to turn), 12800
/// is the force whose sixteenth is exactly the drift's swept braking
/// torque (800 = 3200 × 0.25, both exact in binary), so the locking
/// pedal leaves the tuned drift bit for bit (pinned below), and 2 is
/// where the kart's slip ticks bottom out (4 buys nothing more).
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
            d.brake_assist, 0.,
            "{} carries brake assist again - playtesting asked for v20's lock-up pedal",
            d.id
        );
        assert_eq!(
            d.brake_force, 12800.,
            "{}'s pedal no longer locks - playtesting asked for wheels that lock when it brakes",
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
/// slides, the base game's own tyre emitter fires at each sliding
/// wheel's contact - the playtest asked for the tyre emitter to be the
/// skid effect, where the pack first authored a smaller puff of its own -
/// and dark streaks mark the ground beneath, their marks overlapping
/// into one streak rather than a row of dots (see the provenance notes in
/// package.json). The slide has to be real before any of it fires: the
/// pack doubles the default `min_slip` to 6.0, because at 3.0 even a tap
/// of the turn key at cruising speed fired the effect (a 0.4 s tap at
/// 15.5 m/s peaked at 4.3 with the tyres gripping) while a hard brake
/// into a drift peaks at 8 or above. All of it stays cosmetic: every
/// client derives the slide from the vehicle's presented motion, with
/// nothing riding on the wire.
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
            Some("v20/emitter/vehicletireemitter"),
            "{} no longer sprays the base game's tyre dust at its sliding wheels",
            d.id
        );
        assert_eq!(
            (skid.min_slip, skid.full_slip),
            (6.0, 12.0),
            "{}'s skid sensitivity has drifted off the real-slides-only tuning",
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

/// Every shipped kart drifts when the driver brakes into a turn at
/// speed, the pack's answer to the report that the karts cannot be
/// drifted when braking (see speedkart_traction.rs): v20's brakes stop
/// the kart in under a second from top speed, below any slide's window,
/// so a braked turn is bit for bit a straight stop. Above the drift
/// speed a braking turn backs the brake's demand off to the drift's
/// brake share and shrinks the tyre's lateral room - the cornering
/// share of its friction circle - by `grip`, so the kart keeps its
/// speed in the window, slides where v20 stopped, and stays steered.
/// The brake share is 1/16 so the locking pedal's 12800 reproduces the
/// swept braking torque exactly (12800 × 1/16 = 800 = 3200 × 0.25,
/// both exact in binary floating point): the drift the sweeps tuned is
/// bit for bit the drift that ships. The values are the sweeps'
/// winners, not round numbers: 16 m/s is where the drift window opens
/// wide enough for a slide to build (at 20 the kart fell out of the
/// window before the tyres let go), and 0.25 is the share that slides
/// on (440 slipping wheel-ticks through a held braking turn from
/// 31.8 m/s, where the no-drift run slipped 61 under the hang pair's
/// load transfer) while the slide stays steered - bounded at 2.6°, no
/// spin - and turns the kart 108.6° against the no-drift run's 48.1°,
/// carrying 16.3 m/s out where the brakes left 8.7. The first winner's
/// 0.3 still scrubbed the kart to 8.1 m/s, a stop in play rather than
/// a drift. Braking straight, throttle turns, and driving below 16 m/s
/// stay bit for bit v20.
#[test]
fn the_shipped_speedkart_karts_drift_when_they_brake_at_speed() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        let drift = d
            .drift
            .as_ref()
            .unwrap_or_else(|| panic!("{} does not drift at all", d.id));
        assert_eq!(
            drift.min_speed, 16.,
            "{}'s drift speed has drifted off the tuning",
            d.id
        );
        assert_eq!(
            drift.grip, 0.25,
            "{}'s drift grip has drifted off the tuning",
            d.id
        );
        assert_eq!(
            drift.brake,
            Some(0.0625),
            "{}'s drift brake share no longer reproduces the swept torque at the locking pedal's force",
            d.id
        );
    }
}

/// Every shipped kart hangs longer off a jump: the pack's hang tuning.
/// `gravity_scale` 0.75 falls the kart at 0.75 of v20's gravity, so a
/// ramp launch carries 1.31 s of hang against 1.04 s at full weight,
/// and every tyre's frictions scale by 1 / 0.75 - 6.6666665 against
/// v20's 5 - to hold the friction circles at their v20 size: the wheel
/// load scales with the gravity, so uncompensated the lighter kart
/// would drift less (82.9° of yaw through the held braking turn against
/// 108.6° with the pair) and grip less. The pair costs 2 cm of ride
/// height and measures clean everywhere else: launch and landing speeds
/// within 0.3 m/s of v20's, no pogo off the ramp's lip, the drift's
/// slide and the grip turns' bite intact.
#[test]
fn the_shipped_speedkart_karts_hang_on_a_lighter_gravity() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        assert_eq!(
            d.gravity_scale,
            Some(0.75),
            "{}'s hang has drifted off the tuning",
            d.id
        );
        for w in &d.wheels {
            assert_eq!(
                (w.tire.static_friction, w.tire.kinetic_friction),
                (6.6666665, 6.6666665),
                "{}'s tyres no longer hold their v20-sized friction circles under the hang pair",
                d.id
            );
        }
    }
}

/// The karts keep their tyre dust on the slide: the Add-On's datablocks
/// carried a tyre emitter that sprayed at every grounded wheel while
/// the kart moved, but the playtest found the puffs read as smoke, and
/// the pack drops them - the base game's tyre emitter fires at each
/// sliding wheel's contact instead (pinned above), so the dust means a
/// slide. A datablock sprays while driving again, and the karts read as
/// smoking on straights, this guard fails.
#[test]
fn the_shipped_speedkart_karts_keep_their_tyre_dust_on_the_slide() {
    let pack = bri_vehicles::Pack::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../content/speedkart-pack/speedkart-karts/assets/vehicles.json"
    ))
    .expect("the speedkart karts pack loads");
    for d in &pack.definitions {
        assert!(
            !d.authored.contains_key("tireemitter"),
            "{} sprays tyre dust while it drives again",
            d.id
        );
    }
}
