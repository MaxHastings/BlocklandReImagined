//! What is worth doing this tick: the objective, an opportunity, a shot, arming, exploring, respawning.
use super::*;

/// What this phase hands on.
pub(super) struct Stakes {
    pub(super) holding: bool,
    pub(super) grabbing: bool,
    pub(super) interaction_enemy: Option<Knowledge>,
    pub(super) vehicle_weapon: bool,
    pub(super) can_retaliate: bool,
    pub(super) objective: Option<objectives::View>,
    pub(super) opportunity: Option<interactions::Opportunity>,
    pub(super) objective_holding: bool,
    pub(super) objective_hold_control: bool,
    pub(super) shot: Shot,
    pub(super) contest_engaged: bool,
    pub(super) menace: f32,
    pub(super) mounted: Option<u64>,
    pub(super) allies: BTreeSet<OwnerId>,
    pub(super) cover: Option<(Vec3, objectives::View)>,
    pub(super) arm: Option<(Vec3, f32)>,
    pub(super) damageable: bool,
    pub(super) gate: surprise::Gate,
    pub(super) hurt_now: bool,
    pub(super) flanks: [Option<Vec3>; 2],
    pub(super) intents: Vec<(OwnerId, claims::Intent)>,
    pub(super) seats: Option<u64>,
    pub(super) mount: Option<u64>,
    pub(super) sightline: Option<claims::Sightline>,
    pub(super) carries: Option<(u64, Vec3)>,
    pub(super) explore_to: Option<Vec3>,
    pub(super) respawn_worth: f32,
    pub(super) deficit: f32,
    pub(super) target_gone: bool,
    pub(super) kind: std::sync::Arc<BotKind>,
    pub(super) spare_band: Option<(f32, f32)>,
    pub(super) exposed: f32,
    pub(super) idle_player: Option<Vec3>,
}

impl Session {
    pub(super) fn bot_appraise(
        &mut self,
        bot: OwnerId,
        tick: u64,
        senses: &Senses,
    ) -> Result<Option<Stakes>> {
        let &Senses {
            ref state,
            eye,
            ref driving,
            feet,
            ref body,
            leash,
            swim,
            wet,
            ref sight,
            hurt_by,
            threat,
            ..
        } = senses;
        let &Hand { held, weapon, .. } = &senses.hand;
        // Holding something with its tool: carry it to open space to throw.
        let holding = self.held_by(bot).is_some();
        let grabbing = holding || self.is_reaching(bot);
        let interaction_enemy = sight
            .target
            .map(|s| Knowledge {
                subject: s.owner,
                at: s.real,
                observed: tick,
                expires: tick + ticks(self.bots.brains[&bot].kind.memory_seconds),
            })
            .or(self.bots.brains[&bot].memory)
            .or(hurt_by)
            .filter(|_| leash.holds(feet));
        let vehicle_weapon = self.bot_vehicle_weapon(bot).is_some();
        let can_retaliate = vehicle_weapon
            || self.bot_spare_gun(bot, tick).is_some()
            || self.bots.brains[&bot].kind.body_attack()
            || hand_combat::has_possible_attack(self, bot);
        let ranged_in_hand = held.is_some_and(|w| !w.melee);
        let objective = self.bot_objective(bot, tick).filter(|view| {
            // A carrier keeps delivering (it shoots back on the way); one
            // that can shoot back on the way does not stop for a hurt from
            // an enemy it sees.
            if view.committed
                || view.feet_only()
                    && ranged_in_hand
                    && threat.is_some_and(|k| sight.target.is_some_and(|s| s.owner == k.subject))
            {
                return true;
            }
            // A different visible hostile is an ordinary combat interruption,
            // not execution of the retained intended-participant action.
            view.enemy
                .is_none_or(|target| sight.target.is_none_or(|seen| seen.owner == target))
        });
        // Far on foot from where an objective's next step needs only its
        // feet (not carrying its delivery yet), a vehicle on the way there is
        // worth taking as a player would (`bot_interaction`): the
        // objective's point is where the drive must serve.
        let objective_to = objective
            .filter(|view| {
                view.feet_only()
                    && !view.committed
                    && !view.waiting
                    && driving.is_none()
                    && !self.seated(bot)
                    && flat(view.point - feet).length() > OBJECTIVE_DRIVE_FROM
            })
            .map(|view| view.point);
        // Objective reservations use the bot itself as their subject. Hand a
        // reservation the objective moved on from back before combat
        // discovery sees it and mistakes it for a failure. Successful policy
        // progress must not cool down the next action on the same physical
        // resource. One left when the objective ended is the opportunity's
        // to judge (`bot_interaction` hands back what it no longer wants).
        if self
            .bots
            .claims
            .owner_claim(bot, tick)
            .is_some_and(|claim| {
                claim.subject == bot
                    && objective.is_some_and(|view| view.resource != Some(claim.resource))
                    && !(objective_to.is_some()
                        && matches!(claim.resource, claims::Resource::Seat { .. }))
            })
        {
            self.bots.claims.release_interaction(bot);
        }
        // A live objective reservation is not a combat opportunity. Both use
        // the same advisory leases, occupancy and native action admission.
        // Nor is anything taken up before its planning turn in a new game
        // or round has said what that game asks (the body it would push at
        // an enemy may be the game's own ball).
        let unplanned = self.bots.brains[&bot].objective.unplanned();
        if unplanned {
            self.bots.claims.release_owner(bot);
        }
        let opportunity = if unplanned || objective.is_some_and(|view| view.resource.is_some()) {
            None
        } else {
            self.bot_interaction(
                bot,
                interaction_enemy,
                objective.is_none(),
                objective_to,
                tick,
            )
        };
        let objective_holding = objective
            .and_then(|view| view.held)
            .is_some_and(|target| self.held_by(bot) == Some(target));
        let objective_hold_control = objective.is_some_and(|view| {
            view.trigger.is_some() && matches!(view.resource, Some(claims::Resource::Body { .. }))
        });
        let Shot {
            crew_ready,
            attack_clear,
            ally_in_way,
            harm,
            mounted_charging,
            charged_ready,
            target_velocity,
        } = self.bot_shot(bot, weapon, sight.target, eye, tick);

        // A known noncombat body/tool cannot resolve a threat by staring at
        // it. Keep its useful objective; unknown scripted attacks retain their
        // existing behavior rather than being silently classified as harmless.
        // At a body an opponent is also moving, staying engaged in the
        // contest keeps this side's intention live (`contest::engaged`).
        let contest_engaged = objective
            .and_then(|view| view.resource)
            .is_some_and(|resource| contest::engaged(self, bot, resource, feet));
        self.bots.brains.get_mut(&bot).unwrap().contest_body = objective
            .and_then(|view| view.resource)
            .and_then(|resource| match resource {
                claims::Resource::Body { vehicle } => Some(vehicle),
                claims::Resource::Seat { .. } => None,
            });
        // How much going after the enemy in sight is worth (`bot_menace`):
        // nothing when it cannot hurt them; with nothing at stake, all of
        // it; more for one that hurt it; at play, all of it for one that
        // contests the body it works or that the play names, less for one
        // armed elsewhere and less still for one unarmed.
        let menace = self.bot_menace(
            objective.as_ref(),
            sight.target,
            threat,
            contest_engaged,
            can_retaliate,
        );
        let mounted = self.mounted(bot).map(|(vehicle, _)| vehicle);
        let allies = self.claim_allies(bot, tick);
        // A teammate has the body it works: it covers it (`contest::cover`).
        let cover = objective.and_then(|view| {
            contest::cover(self, bot, view.resource?, feet, view.heading).map(|point| (point, view))
        });
        // Nothing to attack with (a driver has its chassis), an enemy about
        // and no peaceful objective: it arms itself from a weapon in sight
        // before it goes after anyone. Armed and in a game, a better weapon
        // in sight is an upgrade it may go for (`arming`).
        let enemy_known =
            sight.target.is_some() || threat.is_some() || self.bots.brains[&bot].memory.is_some();
        let enemy_distance = sight
            .target
            .map(|seen| seen.feet)
            .or(self.bots.brains[&bot].memory.map(|k| k.at))
            .map(|at| flat(at - feet).length());
        // It arms with nothing to fight with and an enemy about, or
        // upgrades in a game with nothing else at stake.
        let wants_arm = driving.is_none()
            && (!can_retaliate || objective.is_none())
            && self.bots.brains[&bot].kind.weapons
            && self.bots.brains[&bot].kind.weight("arm") > 0.0
            && if can_retaliate {
                self.game_of(bot).is_some()
            } else {
                enemy_known
            };
        let arm = if wants_arm {
            arming::arm_point(self, bot, feet, enemy_distance, can_retaliate, tick)
        } else {
            self.bots.brains.get_mut(&bot).unwrap().arming.clear();
            None
        };
        // A spawn-protected target is watched; its reaction waits until it
        // can be hurt.
        let damageable = sight.target.is_none_or(|s| !self.spawn_protected(s.owner));
        // What guards the surprise chooser: carrying an objective, urgency.
        let carrying = objective_holding || self.surprise_carrying(bot, objective.as_ref());
        let gate = self.surprise_gate(bot, feet, carrying, threat, tick);
        // Hurt just now, and it matters (low health, or from close by).
        let hurt_now = hurt_by.is_some() && gate.urgent;
        let flanks = sight.target.map_or([None, None], |seen| {
            self.surprise_flanks(bot, feet, seen.real)
        });
        // Teammates' intents, and what this bot exposes to them (`team`).
        // A kind with no teamwork pays nothing for them.
        let intents = if self.bots.brains[&bot].kind.team.teamwork > 0.0 {
            self.team_intents(bot, tick)
        } else {
            Vec::new()
        };
        let seats = self.team_seats(bot);
        let mount = self.mounted(bot).map(|(v, _)| v);
        let sightline = if driving.is_none() {
            self.team_sightline(
                bot,
                eye,
                sight
                    .target
                    .map(|s| s.real)
                    .or(self.bots.brains[&bot].memory.map(|k| k.at)),
            )
        } else {
            None
        };
        let carries = driving.as_ref().and_then(|_| self.team_carries(bot, feet));
        // Going to find the game (`explore`): a place to look, when it
        // knows of no fight, has no objective, and enemies play.
        let memory = self.bots.brains[&bot].search_knowledge(tick);
        self.bots.brains.get_mut(&bot).unwrap().explore.note(
            feet,
            memory,
            body.width,
            body.step,
            body.height,
            tick,
        );
        let explore_to = (!self.bots.brains[&bot].tethered()
            && sight.target.is_none()
            && memory.is_none()
            && threat.is_none()
            && objective.is_none()
            && swim.is_none()
            // A passenger goes where its driver takes it.
            && (driving.is_some() || !self.seated(bot))
            && self.bot_enemies_about(bot, &self.bots.brains[&bot].kind))
        .then(|| self.bot_explore_target(bot, feet, eye, body, &intents, tick))
        .flatten();
        // Whether it may respawn itself, trapped: not while it rides, nor
        // where a respawn it chose brought it (it would only come back),
        // and only as the game's rules let a player (`allow_suicide`).
        let confinement_radius = 2.0 * PINNED;
        let epoch = self.simulation.support_epoch();
        let other_near = self.bots.brains[&bot].confined.is_some()
            && self.peers.iter().any(|(owner, peer)| {
                *owner != bot
                    && peer.combat.alive
                    && Vec3::from(peer.player.state().feet).distance(feet)
                        < confinement_radius + peer.player.tuning().width
            });
        let respawn_worth = {
            let brain = self.bots.brains.get_mut(&bot).unwrap();
            let (began, ended) = match brain.life {
                Some((at, ended)) if at.is_finite() => (at, ended),
                Some((_, ended)) => (feet, ended),
                None => (feet, false),
            };
            let ended = ended
                && trap_distance(feet, began, state.grounded || wet || state.jetting)
                    <= 2.0 * PINNED;
            brain.life = Some((began, ended));
            brain.confined = valid_confinement(brain.confined, feet, epoch, other_near)
                .filter(|_| brain.kind.weight("respawn") > 0.0);
            let confined_worth = brain
                .confined
                .filter(|_| state.grounded && !wet)
                .map_or(0.0, |(at, since, _)| trapped(Some((at, since, tick))));
            let worth = trapped(brain.pinned).max(confined_worth);
            if worth > 0.0
                && !ended
                && self.mounted(bot).is_none()
                && self.package_policy("suicide", bot).is_ok()
            {
                worth
            } else {
                0.0
            }
        };
        // Pressure multiplies only objective utility. Avoid walking every
        // team roster when the bot has no objective to score.
        let deficit = if objective.is_some() && self.bots.brains[&bot].kind.team.pressure != 0.0 {
            self.team_deficit(bot)
        } else {
            0.0
        };
        // The target it went after died or left (not merely out of sight).
        let target_gone = self.bots.brains[&bot]
            .choice_was
            .target
            .is_some_and(|t| !self.peers.get(&t).is_some_and(|p| p.combat.alive));
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        let kind = brain.kind.clone();
        // The grounded objective owns its hold controls, including ordinary
        // release of a different body caught by the real ray. Legacy carry
        // must not take over that recovery or start a combat swing.
        if !holding || objective_hold_control {
            brain.carry = None;
        } else if brain.carry.is_none() {
            brain.carry = Some(Carry {
                to: Spot::Looking(0),
                since: tick,
                swing: None,
            });
        }
        // Where to throw from, looked for over as many ticks as the shared
        // ray budget takes.
        if let Some(Spot::Looking(from)) = brain.carry.map(|c| c.to) {
            let to = self.bot_open_spot(bot, feet, from);
            if let Some(carry) = self.bots.brains.get_mut(&bot).unwrap().carry.as_mut() {
                carry.to = to;
            }
        }
        // Alone at the controls, the free gun a seat away is its weapon,
        // but for one the chassis runs down before the gun can: inside its
        // near edge (`bot_runs_over_near`).
        let spare_band = self
            .bot_spare_gun(bot, tick)
            .map(|g| g.band())
            .filter(|(near, _)| {
                !sight
                    .target
                    .is_some_and(|seen| self.bot_runs_over_near(bot, seen.owner, *near))
            });
        // What getting through the next opening on its route would cost it
        // in health, to the enemies it knows of that cover it.
        let exposed = if objective.is_some() && !objective.is_some_and(|view| view.committed) {
            let mut threats: Vec<OwnerId> = sight.target.iter().map(|seen| seen.owner).collect();
            for k in [threat, hurt_by].into_iter().flatten() {
                if !threats.contains(&k.subject) {
                    threats.push(k.subject);
                }
            }
            self.bot_exposure(bot, &threats, feet)
        } else {
            0.0
        };
        // A destination is not sight: attacks still use the normal sight path.
        let idle_player = if self.bots.brains[&bot].seek_players_when_idle {
            self.peers
                .iter()
                .filter(|(owner, _)| {
                    !self.bots.brains.contains_key(owner)
                        && self.bot_enemy(bot, &self.bots.brains[&bot].kind, **owner)
                })
                .map(|(owner, peer)| (*owner, Vec3::from(peer.player.state().feet)))
                .min_by(|(a_id, a), (b_id, b)| {
                    a.distance_squared(feet)
                        .total_cmp(&b.distance_squared(feet))
                        .then(a_id.cmp(b_id))
                })
                .map(|(_, at)| at)
        } else {
            None
        };
        let shot = Shot {
            crew_ready,
            attack_clear,
            ally_in_way,
            harm,
            mounted_charging,
            charged_ready,
            target_velocity,
        };
        Ok(Some(Stakes {
            holding,
            grabbing,
            interaction_enemy,
            vehicle_weapon,
            can_retaliate,
            objective,
            opportunity,
            objective_holding,
            objective_hold_control,
            shot,
            contest_engaged,
            menace,
            mounted,
            allies,
            cover,
            arm,
            damageable,
            gate,
            hurt_now,
            flanks,
            intents,
            seats,
            mount,
            sightline,
            carries,
            explore_to,
            respawn_worth,
            deficit,
            target_gone,
            kind,
            spare_band,
            exposed,
            idle_player,
        }))
    }
}
