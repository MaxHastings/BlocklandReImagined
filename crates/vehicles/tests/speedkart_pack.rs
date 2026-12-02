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
