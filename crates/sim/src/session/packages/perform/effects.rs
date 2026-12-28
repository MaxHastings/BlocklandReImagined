//! What the engine does for the `effects` operations
//! (`bri_package_runtime::ops::effects`).
use super::*;

impl Perform for ops::ShowBox {
    fn perform(self, session: &mut Session, _cx: OpCall<'_>) -> Result<()> {
        let ops::ShowBox { player, area, tool } = self;
        session.show_box(player, area, &tool)
    }
}
impl Perform for ops::ShowShapes {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, .. } = cx;
        let ops::ShowShapes { owner, key, shapes } = self;
        session.show_shapes(package, owner, &key, shapes)
    }
}
impl Perform for ops::Beam {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::Beam {
            from,
            to,
            color,
            width,
            seconds,
            muzzle,
        } = self;
        session.take_cue(package)?;
        session.cues.emit(
            tick,
            crate::presentation::CueKind::Beam {
                to,
                color,
                width,
                seconds,
                muzzle: muzzle.filter(|m| session.peers.contains_key(m)),
            },
            from,
        );
        Ok(())
    }
}
impl Perform for ops::BodyFlash {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::BodyFlash {
            player,
            color,
            seconds,
        } = self;
        let feet = session
            .peers
            .get(&player)
            .map(|peer| peer.player.state().feet)
            .context("No such player")?;
        session.take_cue(package)?;
        session.cues.emit(
            tick,
            crate::presentation::CueKind::BodyFlash {
                owner: player,
                color,
                seconds,
            },
            feet,
        );
        Ok(())
    }
}
impl Perform for ops::BodyShell {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::BodyShell {
            player,
            shell,
            strength,
            seconds,
        } = self;
        let feet = session
            .peers
            .get(&player)
            .map(|peer| peer.player.state().feet)
            .context("No such player")?;
        session.take_cue(package)?;
        session.cues.emit(
            tick,
            crate::presentation::CueKind::BodyShell {
                owner: player,
                shell,
                strength,
                seconds,
            },
            feet,
        );
        Ok(())
    }
}
impl Perform for ops::EffectAt {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::EffectAt {
            effect,
            position,
            direction,
            scale,
        } = self;
        session.take_cue(package)?;
        session.cues.emit(
            tick,
            crate::presentation::CueKind::WeaponEffect {
                source: bri_weapons::TargetId::Map(0),
                definition: effect,
                node: String::new(),
                seconds: 0.,
                image: None,
                hand: None,
                direction: Some(direction),
                contact: None,
                scale,
            },
            position,
        );
        Ok(())
    }
}
impl Perform for ops::SetTeleportSound {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        session.take_cue(cx.package)?;
        session.map_teleporters.set_sound(self.profile);
        Ok(())
    }
}
impl Perform for ops::PlayThread {
    fn check(&self, session: &Session, cx: OpCall<'_>) -> Result<()> {
        ensure!(session.peers.contains_key(&self.player), "No such player");
        session.check_cue(cx.package)?;
        if self.after > 0.0 {
            session.check_thread_schedule(self.player)?;
        }
        Ok(())
    }
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::PlayThread {
            player,
            thread,
            sequence,
            after,
        } = self;
        ensure!(session.peers.contains_key(&player), "No such player");
        session.take_cue(package)?;
        if after > 0.0 {
            // A schedule is in whole milliseconds and fires on the
            // first tick at or past its time.
            let ms = (f64::from(after) * 1000.0).round() as u64;
            let ticks = (ms * bri_world::TICKS_PER_SECOND).div_ceil(1000);
            session.schedule_thread(player, tick + ticks, thread, &sequence)
        } else {
            session.play_thread(tick, player, thread, &sequence);
            Ok(())
        }
    }
}
impl Perform for ops::Sound {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::Sound {
            profile,
            at,
            volume,
            pitch,
            radius,
        } = self;
        session.take_cue(package)?;
        // As authored keeps the plain messages every client already knows.
        let scaled = volume != 1.0 || pitch != 1.0 || radius != 0.0;
        match at {
            bri_package_runtime::ops::SoundAt::Player(player) => {
                ensure!(session.peers.contains_key(&player), "No such player");
                session.notify(
                    player,
                    if scaled {
                        Notice::SoundShaped {
                            profile,
                            volume,
                            pitch,
                            radius,
                        }
                    } else {
                        Notice::Sound(profile)
                    },
                );
            }
            bri_package_runtime::ops::SoundAt::Speech { actor, position } => {
                ensure!(session.peers.contains_key(&actor), "No such speech actor");
                let sound = session
                    .weapons
                    .pack
                    .sounds
                    .get(&profile)
                    .context("Unknown speech profile")?;
                ensure!(!sound.looping && !sound.music, "Speech must be a one-shot");
                if !session.is_voice_muted(actor) {
                    session.cues.emit(
                        tick,
                        crate::presentation::CueKind::SoundShaped {
                            speaker: Some(actor),
                            profile,
                            volume,
                            pitch,
                            radius,
                        },
                        position,
                    );
                }
            }
            bri_package_runtime::ops::SoundAt::Position(position) => session.cues.emit(
                tick,
                if scaled {
                    crate::presentation::CueKind::SoundShaped {
                        speaker: None,
                        profile,
                        volume,
                        pitch,
                        radius,
                    }
                } else {
                    crate::presentation::CueKind::WeaponSound { profile }
                },
                position,
            ),
            bri_package_runtime::ops::SoundAt::Attached(object) => {
                let position = session.object_centre(object).context("No such object")?;
                session.cues.emit(
                    tick,
                    crate::presentation::CueKind::AttachedSound {
                        object,
                        profile,
                        volume,
                        pitch,
                        radius,
                    },
                    position.to_array(),
                );
            }
        }
        Ok(())
    }
}
impl Perform for ops::StopSound {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let ops::StopSound { player, profile } = self;
        session.take_presentation(cx.package, player)?;
        session.notify(player, Notice::StopSound { profile });
        Ok(())
    }
}
impl Perform for ops::StopSoundOn {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, tick, .. } = cx;
        let ops::StopSoundOn { object, profile } = self;
        session.take_cue(package)?;
        // A gone object's attached voices are cleaned up with it on every
        // client, so there is nothing left to tell them to stop.
        if let Some(position) = session.object_centre(object) {
            session.cues.emit(
                tick,
                crate::presentation::CueKind::StopAttachedSound { object, profile },
                position.to_array(),
            );
        }
        Ok(())
    }
}
impl Perform for ops::WorldVolume {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, .. } = cx;
        let ops::WorldVolume {
            player,
            scale,
            seconds,
            fade,
        } = self;
        session.take_cue(package)?;
        let set = crate::session::WorldVolumeSet {
            scale,
            seconds,
            fade,
        };
        match player {
            Some(player) => {
                ensure!(session.peers.contains_key(&player), "No such player");
                session.notify(player, Notice::WorldVolume(set));
            }
            None => {
                let peers: Vec<u64> = session.peers.keys().copied().collect();
                for peer in peers {
                    session.notify(peer, Notice::WorldVolume(set));
                }
            }
        }
        Ok(())
    }
}
impl Perform for ops::Ambient {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, .. } = cx;
        let ops::Ambient {
            player,
            key,
            track,
            volume,
            fade,
            at,
            range,
            environment,
        } = self;
        session.take_cue(package)?;
        let play = crate::session::AmbientPlay {
            key,
            track,
            volume,
            fade,
            at,
            range,
            environment,
        };
        match player {
            Some(player) => {
                ensure!(session.peers.contains_key(&player), "No such player");
                // The host's environment volumes scale every bed of the
                // track it names, the player's own included.
                let gain = session.ambient_gain(play.environment);
                session.notify(
                    player,
                    Notice::Ambient(crate::session::tools::scaled_ambient(play, gain)),
                );
            }
            None => ensure!(
                session.play_ambient_all(play),
                "at most {} ambient sounds play for everyone at once",
                ops::MAX_AMBIENT
            ),
        }
        Ok(())
    }
}
impl Perform for ops::Music {
    fn perform(self, session: &mut Session, cx: OpCall<'_>) -> Result<()> {
        let OpCall { package, .. } = cx;
        let ops::Music {
            player,
            track,
            looping,
            fade,
            volume,
        } = self;
        session.take_cue(package)?;
        let play = crate::session::MusicPlay {
            track,
            looping,
            fade,
            volume,
        };
        match player {
            Some(player) => {
                ensure!(session.peers.contains_key(&player), "No such player");
                session.notify(player, Notice::Music(play));
            }
            None => session.play_music_all(play),
        }
        Ok(())
    }
}
