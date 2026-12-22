use super::*;

#[test]
fn melee_footwork_steps_in_out_aside_and_stands_unlike_its_neighbours() {
    let (forward, right) = (Vec3::NEG_Z, Vec3::X);
    let steps = |bot| {
        (0..1200)
            .map(|t| footwork(bot, t, forward, right, true))
            .collect::<Vec<_>>()
    };
    for bot in 1..=4 {
        let s = steps(bot);
        let into = s.iter().filter(|d| d.dot(forward) > 0.0).count();
        let out = s.iter().filter(|d| d.dot(forward) < 0.0).count();
        let aside = s.iter().filter(|d| d.dot(right).abs() > 0.0).count();
        let still = s.iter().filter(|d| **d == Vec3::ZERO).count();
        assert!(
            into > 150 && out > 150 && aside > 150 && still > 150,
            "bot {bot}: {into} {out} {aside} {still}"
        );
        // Net drift stays small: it does not walk off its band.
        let net: f32 = s.iter().map(|d| d.dot(forward)).sum::<f32>() / s.len() as f32;
        assert!(net.abs() < 0.2, "bot {bot} drifts {net}");
    }
    assert_ne!(steps(1), steps(2));
    // At the edge of its reach it never steps back out of it.
    for bot in 1..=4 {
        assert!((0..1200).all(|t| footwork(bot, t, forward, right, false).dot(forward) >= 0.0));
    }
}
