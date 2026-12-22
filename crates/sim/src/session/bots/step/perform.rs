//! Carrying the tick out: the controls pressed, the trigger, the callout.
use super::*;

/// What a bot has decided this tick, for [`Session::bot_act`] to carry out.
pub(super) struct Act {
    pub(super) input: MoveInput,
    pub(super) wanted: Option<Waypoint>,
    pub(super) behaviour: Behaviour,
    pub(super) weapon: Option<Weapon>,
    pub(super) bite: Option<crate::bot_kind::BotMelee>,
    pub(super) native: hand_combat::Decision,
    pub(super) native_choice: Option<hand_combat::Choice>,
    pub(super) target: Option<Seen>,
    /// It means to attack now.
    pub(super) fire: bool,
    pub(super) grabbing: bool,
    pub(super) gunning: bool,
    pub(super) vehicle_weapon: bool,
    pub(super) charged_ready: bool,
    pub(super) mounted_charging: bool,
    pub(super) objective: Option<objectives::View>,
    /// A goof's trigger (a spray can held, a tool clicked), which takes the
    /// trigger as an objective's tool does.
    pub(super) goof_trigger: Option<bool>,
    pub(super) breach: Option<breach::Action>,
    pub(super) callout: Option<String>,
}

impl Session {
    /// What it does with its hands and feet this tick, once its mind is
    /// made up: the trigger (tapped, held or let go to fire a charge), the
    /// move, a callout, a bite, an objective's tool and seat, and the
    /// weapon it takes out for the fight.
    pub(super) fn bot_act(
        &mut self,
        bot: OwnerId,
        tick: u64,
        sequence: u64,
        act: Act,
    ) -> Result<()> {
        let Act {
            input,
            wanted,
            behaviour,
            weapon,
            bite,
            native,
            native_choice,
            target,
            fire,
            grabbing,
            gunning,
            vehicle_weapon,
            charged_ready,
            mounted_charging,
            objective,
            goof_trigger,
            breach,
            callout,
        } = act;
        let brain = self.bots.brains.get_mut(&bot).unwrap();
        // Tap the trigger so semi-automatic weapons keep firing; a tool
        // that holds (as its data says, or reaching or holding now) keeps
        // it down.
        let charging = weapon.is_some_and(|w| w.charge);
        let held_down = grabbing || charging || weapon.is_some_and(|w| w.hold);
        // Each bot taps on its own beat, so gunners do not fire in unison.
        let beat = cadence::beat(bot, cadence::salt::FIRE, tick, 40);
        let pulse = fire && !held_down && beat && bite.is_none();
        // A charged weapon is held until letting go fires it, then let go.
        let pulse = pulse
            || fire
                && charging
                && (if vehicle_weapon {
                    charged_ready || !mounted_charging && beat
                } else {
                    self.weapons
                        .image_state(ActorId(bot), 0)
                        .is_some_and(|(image, state)| image.fires_on_release(state))
                });
        let bites = bite.as_ref().filter(|_| fire && tick >= brain.next_bite);
        if let Some(m) = bites {
            brain.next_bite = tick + (m.seconds * 120.0).round() as u64;
        }
        // A body's hit pulls no trigger. Native hand charge releases are
        // authorized only on its fair Ready turn and then validated postmove.
        let mut fire = fire && bite.is_none();
        // A gun seat fires the shot the chooser planned and found worth it
        // to its side (`hand_combat::choose`), as a hand weapon does.
        if vehicle_weapon {
            fire &= matches!(native, hand_combat::Decision::Ready(_));
        }
        let mut desired_down = fire && !pulse;
        let last_down = brain.fire_down;
        // A wind-up off target for a tick is kept while its target still
        // stands and the kind's hold time since it was last on target has
        // not run out: a moving enemy is not a reason to start again. On
        // target is firing, or the native chooser's live intent for it (a
        // charge it holds until its release is authorized).
        if charging && (fire || native_choice.is_some()) {
            brain.wind_up_on_target = tick;
        }
        // The attack a wind-up is for still stands: its enemy still in
        // sight, or remembered (a body a step away, round a corner or
        // behind a pillar, drops out of view for a moment), within the
        // kind's hold time since it was last on target. One rule for both
        // hand paths, the native chooser's and the scripted weapons'.
        let attack_stands = (target.is_some() || brain.memory.is_some_and(|k| tick < k.expires))
            && behaviour::paused_hold(brain.wind_up_on_target, tick, brain.kind.hold());
        let winding = !vehicle_weapon
            && charging
            && !fire
            && self
                .weapons
                .image_state(ActorId(bot), 0)
                .is_some_and(|(image, _)| {
                    charged_control::keeps_wind_up(last_down, image, attack_stands)
                });
        desired_down |= winding;
        let mut cancel_hand_charge = !fire && charging && !vehicle_weapon && last_down && !winding;
        if !vehicle_weapon && !matches!(native, hand_combat::Decision::Unsupported) {
            if let Some((image, image_state)) = self.weapons.image_state(ActorId(bot), 0) {
                let tracking_charge = charged_control::keeps_wind_up(
                    last_down,
                    image,
                    native_choice.is_some() || attack_stands,
                );
                // The unchanged participant/equipment intent owns this live
                // wind-up even if range temporarily selected Return/Wander.
                // Objective tool controls below still cancel/preempt it.
                let decision = hand_combat::trigger(
                    image,
                    image_state,
                    last_down,
                    fire && native_choice.is_some() || tracking_charge,
                    fire && matches!(native, hand_combat::Decision::Ready(_)),
                );
                desired_down = decision.down;
                cancel_hand_charge = decision.abort_charge;
            } else {
                desired_down = false;
            }
        }
        let objective_tool = objective.is_some_and(|view| view.trigger.is_some());
        let previous_objective_tool = brain.objective_tool;
        brain.objective_tool = objective_tool;
        if objective_tool {
            // Do not validate a manipulation trigger against yesterday's
            // hostile weapon intent at the post-movement launch gate.
            brain.native_combat_tick = None;
            desired_down = objective.unwrap().trigger.unwrap();
            cancel_hand_charge |= charging && last_down && !previous_objective_tool;
        } else if previous_objective_tool {
            desired_down = false;
            cancel_hand_charge |= charging && last_down;
        }
        if let Some(action) = breach {
            brain.native_combat_tick = None;
            desired_down = action.ready && !last_down;
            cancel_hand_charge |= charging && last_down;
        }
        if let Some(down) = goof_trigger {
            // A goof's click owns the trigger: pressed and let go as a
            // player fidgets, a wind-up's early release and all, never put
            // away as a fight's wind-up off target would be.
            desired_down = down;
            cancel_hand_charge = false;
        }
        brain.acted.trigger = if goof_trigger.is_some() {
            Some(act::Trigger::Goof)
        } else if breach.is_some() {
            Some(act::Trigger::Breach)
        } else if objective_tool {
            Some(act::Trigger::Objective)
        } else {
            (fire || desired_down).then_some(act::Trigger::Fight)
        };
        // Releasing a ready mounted charge is the firing control itself.
        // Preserve that intent before `fire` becomes the requested button
        // state; cancellation would otherwise erase the native charge before
        // the ordinary trigger-release executor could consume it.
        let mounted_release = fire
            && vehicle_weapon
            && charging
            && charged_ready
            && pulse
            && last_down
            && !objective_tool
            && !previous_objective_tool;
        let mut fire_changed = desired_down != last_down;
        fire = desired_down;

        brain.fire_down = desired_down;
        if cancel_hand_charge {
            self.abort_bot_hand_charge(bot)?;
        }
        if !fire && vehicle_weapon {
            self.vehicles.set_fire(bot, false);
            if !mounted_release && let Some(w) = &mut self.vehicles.world {
                w.cancel_weapon_charge(bri_vehicles::OccupantId(bot));
            }
        }
        // Preserve the brain's world aim before a seat converts look into
        // steering or a relative passenger angle.
        let direction = Vec3::new(
            input.yaw.sin() * input.pitch.cos(),
            input.pitch.sin(),
            -input.yaw.cos() * input.pitch.cos(),
        );
        self.bots.brains.get_mut(&bot).unwrap().pressed = input;
        let input = self.bot_seated_input(bot, input, wanted, behaviour, tick, objective)?;
        self.movement(bot, sequence, input)?;
        self.bot_opens_door(bot, tick);
        if let Some(line) = callout {
            self.team_say(bot, line, tick)?;
        }
        if let (Some(m), Some(seen)) = (bites, target) {
            self.bot_bite(bot, seen.owner, m, tick)?;
        }
        if self.bot_gone(bot) {
            return Ok(());
        }
        if behaviour == Behaviour::Objective {
            if let Some(view) = objective {
                // The step's tool slot as planned; one emptied since (the
                // item dropped, thrown or taken by the rules) fails the step,
                // which plans again, rather than the bot's whole turn.
                let filled = |slot: usize| {
                    self.weapons
                        .actor(ActorId(bot))
                        .is_some_and(|a| a.inventory.get(slot).is_some_and(Option::is_some))
                };
                if let Some(slot) = view.equip
                    && !filled(slot)
                {
                    self.bots
                        .brains
                        .get_mut(&bot)
                        .unwrap()
                        .objective
                        .fail(tick, "objective tool slot emptied");
                } else if let Some(slot) = view.equip
                    && self
                        .weapons
                        .actor(ActorId(bot))
                        .is_some_and(|a| a.selected != Some(slot))
                {
                    self.abort_bot_hand_charge(bot)?;
                    self.equip_tool(bot, Some(slot))?;
                    // The newly selected image has its own trigger state.
                    fire_changed = true;
                }
                if let Some((vehicle, seat)) = view.board
                    && self.try_bot_board(bot, vehicle, seat, tick)?
                {
                    self.bots.brains.get_mut(&bot).unwrap().objective.boarded();
                }
            }
            self.bot_objective_act(bot, tick)?;
            if self.bot_gone(bot) {
                return Ok(());
            }
        }
        if let Some(action) = breach
            && self
                .weapons
                .actor(ActorId(bot))
                .is_some_and(|a| a.selected != Some(action.slot))
        {
            self.abort_bot_hand_charge(bot)?;
            self.equip_tool(bot, Some(action.slot))?;
            self.bots.brains.get_mut(&bot).unwrap().fire_down = false;
            return Ok(());
        }
        if breach.is_none()
            && (behaviour != Behaviour::Objective
                || gunning
                || objective.is_some_and(|view| view.enemy.is_some()))
            && target.is_some()
            && !self.vehicles.weapon_seat(bot)
        {
            if let Some(choice) = native_choice {
                // The choice was made against this tick's tools and seat
                // before the bot acted on anything; its own turn can since
                // have changed them (a goof dropped the tool, a rule's hook
                // took it, the bot left the gun seat a seat gun's choice was
                // for). A choice whose slot no longer holds anything is a
                // plan that failed, seen: it is dropped, and the next tick
                // chooses again from what the bot has.
                let holds = |a: &bri_weapons::Actor| {
                    a.inventory.get(choice.slot).is_some_and(Option::is_some)
                };
                if self.weapons.actor(ActorId(bot)).is_some_and(|a| !holds(a)) {
                    let brain = self.bots.brains.get_mut(&bot).unwrap();
                    brain.combat.forget_intent();
                    brain.fire_down = false;
                    return Ok(());
                }
                if self
                    .weapons
                    .actor(ActorId(bot))
                    .is_some_and(|a| a.selected != Some(choice.slot))
                {
                    self.abort_bot_hand_charge(bot)?;
                    self.equip_tool(bot, Some(choice.slot))?;
                    self.bots.brains.get_mut(&bot).unwrap().fire_down = false;
                    return Ok(());
                }
            } else if matches!(native, hand_combat::Decision::Unsupported) {
                self.bot_arm(bot)?;
            }
        }
        if fire_changed || (pulse && matches!(native, hand_combat::Decision::Unsupported)) {
            if self.vehicles.weapon_seat(bot) {
                let _ = self.command(
                    bot,
                    sequence,
                    Command::WeaponTrigger {
                        down: fire && !pulse,
                    },
                );
                return Ok(());
            }
            let down = desired_down;
            if self.weapons.image_state(ActorId(bot), 0).is_some() || !down {
                // A bot's look reaches the host with its trigger.
                let _ = self.weapon_trigger(bot, down, direction, false);
                if down {
                    if breach.is_some() {
                        self.bot_breach_pressed(bot, tick);
                    }
                    self.note_shot(bot);
                    let target = target.map(|s| s.owner);
                    self.surprise_fired(bot, native_choice, target, tick);
                }
            }
        }
        Ok(())
    }
}
