use super::*;

#[test]
fn strafe_legs_vary_about_their_mean() {
    for bot in [1, 7, 42] {
        let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, bot, 0);
        let mean = 3.5;
        let (mut tick, mut legs, mut sides) = (0u64, Vec::new(), Vec::new());
        for _ in 0..400 {
            let side = brain.strafe_leg(tick, mean, &|_| true, false);
            let until = brain.strafe.1;
            legs.push((until - tick) as f32 / 120.0);
            sides.push(side);
            tick = until;
        }
        let n = legs.len() as f32;
        let m = legs.iter().sum::<f32>() / n;
        let sd = (legs.iter().map(|l| (l - m).powi(2)).sum::<f32>() / n).sqrt();
        assert!((m - mean).abs() < 0.25, "bot {bot} mean {m}");
        assert!(sd / m > 0.25, "bot {bot} cv {}", sd / m);
        let kept = sides.windows(2).filter(|w| w[0] == w[1]).count();
        assert!(kept > 40 && kept < 160, "bot {bot} kept on {kept} times");
    }
}

#[test]
fn hits_through_a_leg_turn_the_strafe_once() {
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, 5, 0);
    let side = brain.strafe_leg(0, 3.5, &|_| true, false);
    // Hit on two ticks running, mid-leg: it turns at the first only.
    let first = brain.strafe_leg(10, 3.5, &|_| true, true);
    let second = brain.strafe_leg(11, 3.5, &|_| true, true);
    assert_eq!((first, second), (-side, -side));
    // A new leg may turn at once again.
    let until = brain.strafe.1;
    let next = brain.strafe_leg(until, 3.5, &|_| true, false);
    assert_eq!(brain.strafe_leg(until + 1, 3.5, &|_| true, true), -next);
}

#[test]
fn a_strafe_turns_at_once_from_a_closed_side() {
    let mut brain = Brain::new(None, BotKind::default(), Vec3::ZERO, 3, 0);
    let side = brain.strafe_leg(0, 3.5, &|_| true, false);
    let other = brain.strafe_leg(1, 3.5, &|s| s != side, true);
    assert_eq!(other, -side);
}
