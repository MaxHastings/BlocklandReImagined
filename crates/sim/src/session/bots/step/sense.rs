//! Where the bot stands, the body it moves with and what it notices this tick: sight, its hand, who hurt or threatens it.
use super::*;

/// What this phase hands on.
pub(super) struct Senses {
    pub(super) state: PlayerState,
    pub(super) own_feet: Vec3,
    pub(super) eye: Vec3,
    pub(super) costs: crate::route::Costs,
    pub(super) driving: Option<(Vec3, Body)>,
    pub(super) feet: Vec3,
    pub(super) body: Body,
    pub(super) leash: Leash,
    pub(super) swim: Option<f32>,
    pub(super) wet: bool,
    pub(super) sight: Sight,
    pub(super) followed: Option<Knowledge>,
    pub(super) hand: Hand,
    pub(super) hurt_by: Option<Knowledge>,
    pub(super) threat: Option<Knowledge>,
    pub(super) flee_from: Option<Vec3>,
}

impl Session {
    pub(super) fn bot_sense(
        &mut self,
        bot: OwnerId,
        tick: u64,
        changes: &[(Vec3, Vec3)],
    ) -> Result<Option<Senses>> {
        self.bot_follow_intent(bot, tick);
        let peer = &self.peers[&bot];
        let state = peer.player.state().clone();
        let own_feet = Vec3::from(state.feet);
        let eye = self
            .bot_weapon_origin(bot)
            .unwrap_or_else(|| peer.player.eye());
        // The legs its body can take now, costed from its own tuning: jets
        // when it can lift itself and its kind flies at all.
        let fly_weight = self.bots.brains[&bot].kind.weight("fly");
        // A kind that keeps to its water (`moves: swim`) swims there by
        // itself and takes no swim or jet legs.
        let walker = self.bots.brains[&bot].kind.moves != Moves::Swim;
        let costs = crate::route::Costs {
            swim: walker.then(|| crate::route::Swim::of(peer.player.tuning())),
            jets: (walker && !self.seated(bot))
                .then(|| crate::route::Jets::of(peer.player.tuning(), state.energy, fly_weight))
                .flatten(),
            veer: 0,
        };
        let driving = self.bot_vehicle_body(bot);
        let (feet, mut body) = driving.clone().unwrap_or_else(|| {
            (
                own_feet,
                Body::of_effective(peer.player.tuning(), state.scale),
            )
        });
        // Jets that break a fall make a high edge a way down, as for a
        // player: walked off, braked near the floor (`route::brake_fall`).
        if driving.is_none()
            && costs
                .jets
                .as_ref()
                .is_some_and(|jets| jets.seconds >= JET_DROP_SECONDS)
        {
            body.drop = body.drop.max(JET_DROP);
        }
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        brain.navigate_as(&body);
        brain.collision_changed(feet, &body, changes);
        if driving.is_some() {
            let mounted = self.mounted(bot).map(|(vehicle, _)| vehicle);
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            if brain.mount_anchor.map(|(v, _)| v) != mounted {
                brain.mount_anchor = mounted.map(|v| (v, feet));
            }
        }
        let mut leash = self.bots.brains[&bot].leash(driving.is_some());
        // A passenger goes where its driver takes it: however far that is
        // from its brick, it keeps its enemy (a gunner fights on).
        if driving.is_none() && self.seated(bot) {
            leash.at = feet;
        }
        // A swimmer in water: how tall it is, to keep it under.
        // The live motor tuning already includes scale and posture.
        let height = crate::water::body_height(&state, peer.player.tuning());
        let water = self.simulation.liquid_at(state.feet, height);
        let swim = (self.bots.brains[&bot].kind.moves == Moves::Swim
            && water.is_some_and(|(_, covered)| covered >= SWIM_COVERAGE))
        .then_some(height);
        let wet = water.is_some();
        if self.bot_kind_rules(bot, wet, state.feet, tick)? {
            return Ok(None);
        }
        self.bot_crossed(bot);
        self.surprise_settle(bot, tick);
        let brain = &self.bots.brains[&bot];
        let mut sight = self.bot_sight(bot, brain, eye);
        // A crossing immediately after direct sight can carry that last
        // observation through the opening. It never reads the hidden body.
        let followed = brain
            .memory
            .filter(|k| {
                Some(k.subject) == brain.target
                    && sight.target.is_none()
                    && tick < k.expires
                    && self.bot_enemy(bot, &brain.kind, k.subject)
            })
            .and_then(|k| {
                self.crossings
                    .last_of(ObjectRef::Player(k.subject))
                    .filter(|c| tick.saturating_sub(c.tick) <= 2 && c.tick >= k.observed)
                    .map(|c| Knowledge {
                        at: c.carry.transform_point3(k.at),
                        ..k
                    })
            });
        self.bots.brains.get_mut(&bot).unwrap().resume_scan = sight.resume;
        let Hand {
            native,
            native_choice,
            held,
            bite,
            weapon,
        } = self.bot_hand(bot, sight.target, tick)?;
        // A bite reaches a seated enemy at the hull it sits in, where the
        // bite wears that down (`bot_bite`): that is where it goes, what it
        // looks at, and what it measures its reach to.
        if let (Some(seen), Some(melee)) = (sight.target.as_mut(), bite.as_ref())
            && let Some((_, at)) = self.bite_hull(melee, seen.owner, eye)
        {
            let floor = Vec3::new(at.x, feet.y.min(at.y), at.z);
            seen.feet = floor;
            seen.real = floor;
            seen.aim = at;
            // Its attack aims half a unit below an eye (`bot_act`).
            seen.eye = at + Vec3::Y * 0.5;
        }
        let (hurt_by, threat) = self.bot_evidence(bot, sight.target, feet, tick);
        // Hurt to its kind's `flee_below`, or told to run (`intents`): what
        // it runs from.
        let flee_from = self.bot_flee_from(
            bot,
            sight.target.map(|seen| seen.real),
            hurt_by.or(threat).or(self.bots.brains[&bot].memory),
        );
        let hand = Hand {
            native,
            native_choice,
            held,
            bite,
            weapon,
        };
        Ok(Some(Senses {
            state,
            own_feet,
            eye,
            costs,
            driving,
            feet,
            body,
            leash,
            swim,
            wet,
            sight,
            followed,
            hand,
            hurt_by,
            threat,
            flee_from,
        }))
    }
}
