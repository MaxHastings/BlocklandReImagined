//! Teams: the mechanism an Add-On such as Slayer sets policy on.
use bri_minigames::*;

fn world() -> MinigamesWorld {
    MinigamesWorld::new(Catalog::minimal_vanilla(), PolicyMode::Internet, true).unwrap()
}
fn connect(w: &mut MinigamesWorld, account: u64) -> PlayerId {
    let p = w
        .connect(AccountId(account), format!("Player {account}"), false)
        .unwrap();
    w.set_ready(p, true).unwrap();
    p
}
fn spec(name: &str, color: u8) -> TeamSpec {
    TeamSpec {
        id: None,
        name: name.into(),
        color,
        player_type: None,
    }
}
fn hit(w: &MinigamesWorld, by: PlayerId, victim: PlayerId) -> Decision {
    w.can_damage(
        w.projectile_source(by).unwrap(),
        w.target_for_player(victim).unwrap(),
    )
}

/// Owner plus two members in one game, with Red and Blue.
fn red_blue() -> (MinigamesWorld, GameId, [PlayerId; 3], [TeamId; 2]) {
    let mut w = world();
    let a = connect(&mut w, 1);
    let b = connect(&mut w, 2);
    let c = connect(&mut w, 3);
    w.execute(Command::Create {
        actor: a,
        color: 0,
        settings: Settings::default(),
    })
    .unwrap();
    let game = w.player(a).unwrap().game.unwrap();
    for p in [b, c] {
        w.execute(Command::Join { actor: p, game }).unwrap();
    }
    let (ids, out) = w
        .set_teams(game, vec![spec("Red", 0), spec("Blue", 3)], false, false)
        .unwrap();
    assert_eq!(out, vec![Effect::TeamsConfigured { game }]);
    (w, game, [a, b, c], [ids[0], ids[1]])
}

#[test]
fn friendly_fire_off_spares_teammates_only() {
    let (mut w, game, [a, b, c], [red, blue]) = red_blue();
    for (p, t) in [(a, red), (b, red), (c, blue)] {
        assert_eq!(
            w.assign_team(p, Some(t)).unwrap(),
            vec![Effect::TeamChanged {
                player: p,
                game,
                team: Some(t)
            }]
        );
    }
    assert!(w.allied(a, b) && !w.allied(a, c));
    assert_eq!(hit(&w, a, b), Decision::Deny(Denial::Teammate));
    assert_eq!(hit(&w, a, c), Decision::Allow);
    // Self-damage is the game's own setting, not the team's.
    assert_eq!(hit(&w, a, a), Decision::Allow);
    // Assigning the same team again changes nothing.
    assert!(w.assign_team(a, Some(red)).unwrap().is_empty());

    w.set_teams(
        game,
        vec![
            TeamSpec {
                id: Some(red),
                name: "Red".into(),
                color: 0,
                player_type: None,
            },
            TeamSpec {
                id: Some(blue),
                name: "Blue".into(),
                color: 3,
                player_type: None,
            },
        ],
        true,
        false,
    )
    .unwrap();
    assert_eq!(hit(&w, a, b), Decision::Allow);
}

#[test]
fn same_colour_allies_and_removed_teams_free_their_members() {
    let (mut w, game, [a, b, c], [red, blue]) = red_blue();
    w.assign_team(a, Some(red)).unwrap();
    w.assign_team(c, Some(blue)).unwrap();
    // A second red team: allies only when the game says so.
    let (ids, _) = w
        .set_teams(
            game,
            vec![
                TeamSpec {
                    id: Some(red),
                    name: "Red".into(),
                    color: 0,
                    player_type: None,
                },
                TeamSpec {
                    id: Some(blue),
                    name: "Blue".into(),
                    color: 3,
                    player_type: None,
                },
                spec("Crimson", 0),
            ],
            false,
            true,
        )
        .unwrap();
    let crimson = ids[2];
    assert!(crimson != red && crimson != blue);
    w.assign_team(b, Some(crimson)).unwrap();
    assert!(w.allied(a, b));
    assert_eq!(hit(&w, b, a), Decision::Deny(Denial::Teammate));

    // Dropping Blue leaves its member with no team.
    let (_, out) = w
        .set_teams(
            game,
            vec![TeamSpec {
                id: Some(red),
                name: "Reds".into(),
                color: 0,
                player_type: None,
            }],
            false,
            false,
        )
        .unwrap();
    assert!(out.contains(&Effect::TeamChanged {
        player: c,
        game,
        team: None
    }));
    assert!(out.contains(&Effect::TeamChanged {
        player: b,
        game,
        team: None
    }));
    assert_eq!(w.team_of(a), Some(red));
    assert_eq!(w.game(game).unwrap().teams.get(red).unwrap().name, "Reds");
    assert_eq!(w.assign_team(c, Some(blue)), Err(Error::StaleTeam));
}

#[test]
fn leaving_or_ending_the_game_drops_the_team() {
    let (mut w, game, [a, b, c], [red, blue]) = red_blue();
    w.assign_team(a, Some(red)).unwrap();
    w.assign_team(b, Some(blue)).unwrap();
    w.assign_team(c, Some(blue)).unwrap();
    let out = w.execute(Command::Leave { actor: b }).unwrap();
    assert!(out.contains(&Effect::TeamChanged {
        player: b,
        game,
        team: None
    }));
    assert_eq!(w.team_of(b), None);
    // Outside a game nobody can be put on a team.
    assert_eq!(w.assign_team(b, Some(blue)), Err(Error::NotMember));
    let out = w.execute(Command::End { actor: a }).unwrap();
    assert!(out.contains(&Effect::TeamChanged {
        player: c,
        game,
        team: None
    }));
    assert_eq!(w.team_of(a), None);
}

#[test]
fn teams_are_checked_and_survive_a_save() {
    let (mut w, game, [a, _, c], [red, blue]) = red_blue();
    assert_eq!(
        w.set_teams(game, vec![spec("", 1)], false, false)
            .map(|_| ()),
        Err(Error::InvalidSettings)
    );
    assert_eq!(
        w.set_teams(
            game,
            vec![spec(&"x".repeat(MAX_TEAM_NAME + 1), 1)],
            false,
            false
        )
        .map(|_| ()),
        Err(Error::InvalidSettings)
    );
    assert_eq!(
        w.set_teams(
            game,
            (0..=MAX_TEAMS).map(|i| spec(&format!("T{i}"), 0)).collect(),
            false,
            false
        )
        .map(|_| ()),
        Err(Error::Capacity)
    );
    assert_eq!(
        w.set_teams(
            game,
            vec![
                TeamSpec {
                    id: Some(red),
                    name: "A".into(),
                    color: 0,
                    player_type: None,
                },
                TeamSpec {
                    id: Some(red),
                    name: "B".into(),
                    color: 0,
                    player_type: None,
                },
            ],
            false,
            false
        )
        .map(|_| ()),
        Err(Error::StaleTeam)
    );
    w.assign_team(a, Some(red)).unwrap();
    w.assign_team(c, Some(blue)).unwrap();
    let saved = w.save().unwrap();
    let back = MinigamesWorld::restore(&saved, Catalog::minimal_vanilla()).unwrap();
    assert_eq!(back.team_of(a), Some(red));
    assert_eq!(back.game(game).unwrap().teams, w.game(game).unwrap().teams);
    assert_eq!(hit(&back, a, c), Decision::Allow);

    // A saved player on a team their game does not have is refused.
    let text = String::from_utf8(saved).unwrap();
    let broken = text.replacen(&format!("\"team\": {}", blue.0), "\"team\": 99", 1);
    assert_ne!(broken, text);
    assert!(MinigamesWorld::restore(broken.as_bytes(), Catalog::minimal_vanilla()).is_err());
}

#[test]
fn addon_settings_live_on_games_and_teams_and_only_owners_or_admins_edit() {
    let (mut w, game, [a, b, _], [red, blue]) = red_blue();
    assert!(w.can_edit(a, game));
    assert!(!w.can_edit(b, game));
    w.set_admin(b, true).unwrap();
    assert!(w.can_edit(b, game));
    let change = |team, key: &str, value| SettingChange {
        team,
        key: key.into(),
        value,
    };
    let out = w
        .set_addon_settings(
            game,
            vec![
                change(None, "slayer:lives", Some(SettingValue::Int(3))),
                change(Some(red), "slayer:lives", Some(SettingValue::Int(5))),
            ],
        )
        .unwrap();
    assert_eq!(
        out,
        vec![Effect::AddOnSettings {
            game,
            keys: vec!["slayer:lives".into()]
        }]
    );
    // Setting the same value again changes nothing.
    let same = w
        .set_addon_settings(
            game,
            vec![change(None, "slayer:lives", Some(SettingValue::Int(3)))],
        )
        .unwrap();
    assert!(same.is_empty());
    let g = w.game(game).unwrap();
    assert_eq!(g.addon_settings["slayer:lives"], SettingValue::Int(3));
    assert_eq!(
        g.teams.get(red).unwrap().addon_settings["slayer:lives"],
        SettingValue::Int(5)
    );
    // A kept team keeps its settings through a team list change.
    let specs = vec![TeamSpec {
        id: Some(red),
        name: "Crimson".into(),
        color: 0,
        player_type: None,
    }];
    w.set_teams(game, specs, false, false).unwrap();
    let g = w.game(game).unwrap();
    assert_eq!(
        g.teams.get(red).unwrap().addon_settings["slayer:lives"],
        SettingValue::Int(5)
    );
    assert_eq!(
        w.set_addon_settings(game, vec![change(Some(blue), "slayer:lives", None)]),
        Err(Error::StaleTeam)
    );
    w.set_addon_settings(game, vec![change(None, "slayer:lives", None)])
        .unwrap();
    assert!(w.game(game).unwrap().addon_settings.is_empty());
}

#[test]
fn a_held_respawn_waits_for_a_reset() {
    let (mut w, game, [a, b, _], _) = red_blue();
    let life = match w.player(b).unwrap().life {
        LifeState::Alive { life } => life,
        _ => panic!("alive"),
    };
    w.died(b, life, Some(a)).unwrap();
    w.hold_respawn(b, true).unwrap();
    for _ in 0..1000 {
        w.step().unwrap();
    }
    assert_eq!(
        w.execute(Command::Respawn { actor: b }),
        Err(Error::RespawnHeld)
    );
    let out = w
        .execute(Command::Reset {
            game,
            authority: EventAuthority::System,
        })
        .unwrap();
    assert!(
        out.iter()
            .any(|e| matches!(e, Effect::Spawn { player, .. } if *player == b))
    );
    assert!(!w.player(b).unwrap().respawn_held, "a reset lifts the hold");
}

#[test]
fn a_round_ends_once_until_a_reset() {
    let (mut w, game, [a, b, _], [red, _]) = red_blue();
    let out = w.end_round(game, vec![red], vec![a]).unwrap();
    assert_eq!(
        out,
        vec![Effect::RoundEnded {
            game,
            teams: vec![red],
            players: vec![a]
        }]
    );
    assert!(w.game(game).unwrap().round_over);
    assert_eq!(w.end_round(game, vec![], vec![b]), Err(Error::RoundOver));
    for _ in 0..600 {
        w.step().unwrap();
    }
    w.execute(Command::Reset {
        game,
        authority: EventAuthority::System,
    })
    .unwrap();
    assert!(!w.game(game).unwrap().round_over);
    // Winners belong to the game.
    assert_eq!(
        w.end_round(game, vec![TeamId(99)], vec![]),
        Err(Error::StaleTeam)
    );
    let outsider = connect(&mut w, 9);
    assert_eq!(
        w.end_round(game, vec![], vec![outsider]),
        Err(Error::NotMember)
    );
    assert!(w.end_round(game, vec![], vec![]).is_ok(), "nobody won");
}

/// Team ids are the game's team slots, 1 to `MAX_TEAMS`: 0 is what a Team
/// condition reads for a player on no team, so no team may have it, and a
/// re-added team takes the lowest free slot so ids stay inside the range
/// rules can name. A team named by a slot it does not have yet (a saved
/// build's) comes back with that same id.
#[test]
fn team_ids_are_slots_from_one_that_never_read_as_no_team() {
    let (mut w, game, [a, ..], [red, blue]) = red_blue();
    assert_eq!((red, blue), (TeamId(1), TeamId(2)));
    for round in 0..(MAX_TEAMS * 2) {
        let (ids, _) = w
            .set_teams(
                game,
                vec![
                    TeamSpec {
                        id: Some(blue),
                        name: "Blue".into(),
                        color: 3,
                        player_type: None,
                    },
                    spec(&format!("New {round}"), 1),
                ],
                false,
                false,
            )
            .unwrap();
        assert_eq!(ids, vec![blue, TeamId(1)], "round {round}");
    }
    let (ids, _) = w
        .set_teams(
            game,
            vec![TeamSpec {
                id: Some(TeamId(7)),
                name: "Restored".into(),
                color: 2,
                player_type: None,
            }],
            false,
            false,
        )
        .unwrap();
    assert_eq!(ids, vec![TeamId(7)]);
    w.assign_team(a, Some(TeamId(7))).unwrap();
    assert_eq!(w.team_of(a), Some(TeamId(7)));
    let saved = w.save().unwrap();
    let back = MinigamesWorld::restore(&saved, Catalog::minimal_vanilla()).unwrap();
    assert_eq!(back.team_of(a), Some(TeamId(7)));
    for bad in [0, MAX_TEAMS as u32 + 1] {
        assert_eq!(
            w.set_teams(
                game,
                vec![TeamSpec {
                    id: Some(TeamId(bad)),
                    name: "Out of range".into(),
                    color: 0,
                    player_type: None,
                }],
                false,
                false,
            )
            .map(|_| ()),
            Err(Error::StaleTeam)
        );
    }
}

/// Max (v0.2.3): a team that won on its own points kept them through the
/// reset, so the next round was won the moment it began, forever. The
/// reset itself zeroes the teams' points and members' scores, with no
/// package's reset handler needed; a game that keeps scores keeps both.
#[test]
fn a_reset_starts_team_points_again_unless_scores_are_kept() {
    let (mut w, game, [a, b, _], [red, blue]) = red_blue();
    w.assign_team(a, Some(red)).unwrap();
    w.assign_team(b, Some(blue)).unwrap();
    w.event_team_score(game, blue, 5, true).unwrap();
    w.event_score(b, 2, false).unwrap();
    assert_eq!(w.team_score(game, blue), Ok(7));
    w.end_round(game, vec![blue], vec![]).unwrap();
    for _ in 0..600 {
        w.step().unwrap();
    }
    let out = w
        .execute(Command::Reset {
            game,
            authority: EventAuthority::System,
        })
        .unwrap();
    assert!(out.contains(&Effect::TeamScore {
        game,
        team: blue,
        value: 0
    }));
    assert_eq!(w.team_score(game, blue), Ok(0), "a new round at nothing");
    assert_eq!(w.team_score(game, red), Ok(0));

    w.set_keep_scores(game, true).unwrap();
    w.event_team_score(game, blue, 3, true).unwrap();
    for _ in 0..600 {
        w.step().unwrap();
    }
    w.execute(Command::Reset {
        game,
        authority: EventAuthority::System,
    })
    .unwrap();
    assert_eq!(w.team_score(game, blue), Ok(3), "kept scores stay");
}

#[test]
fn a_new_team_in_a_removed_teams_slot_starts_fresh() {
    let (mut w, game, [_, b, _], [red, blue]) = red_blue();
    w.assign_team(b, Some(blue)).unwrap();
    w.event_team_score(game, blue, 5, true).unwrap();
    w.set_addon_settings(
        game,
        vec![SettingChange {
            team: Some(blue),
            key: "slayer:lives".into(),
            value: Some(SettingValue::Int(5)),
        }],
    )
    .unwrap();
    // Blue goes; a new team takes its free slot.
    let kept = TeamSpec {
        id: Some(red),
        name: "Red".into(),
        color: 0,
        player_type: None,
    };
    let (ids, _) = w
        .set_teams(game, vec![kept, spec("Green", 2)], false, false)
        .unwrap();
    assert_eq!(ids[1], blue, "the lowest free slot");
    let g = w.game(game).unwrap();
    assert!(g.teams.get(blue).unwrap().addon_settings.is_empty());
    assert_eq!(w.team_score(game, blue), Ok(0));
}

/// v0.3.0 W4: a team's own body outranks the game's player type when its
/// members spawn; a team without one spawns as the game's. A body the
/// server does not offer is refused.
#[test]
fn a_team_spawns_its_members_as_its_own_body() {
    let mut catalog = Catalog::minimal_vanilla();
    catalog.player_types.insert("v20.player.playernojet".into());
    let mut w = MinigamesWorld::new(catalog, PolicyMode::Internet, true).unwrap();
    let a = connect(&mut w, 1);
    let b = connect(&mut w, 2);
    w.execute(Command::Create {
        actor: a,
        color: 0,
        settings: Settings::default(),
    })
    .unwrap();
    let game = w.player(a).unwrap().game.unwrap();
    w.execute(Command::Join { actor: b, game }).unwrap();
    let mut red = spec("Red", 0);
    red.player_type = Some("v20.player.playernojet".into());
    let (ids, _) = w
        .set_teams(game, vec![red, spec("Blue", 3)], false, false)
        .unwrap();
    w.assign_team(a, Some(ids[0])).unwrap();
    w.assign_team(b, Some(ids[1])).unwrap();
    assert_eq!(
        w.game(game)
            .unwrap()
            .teams
            .get(ids[0])
            .unwrap()
            .player_type
            .as_deref(),
        Some("v20.player.playernojet")
    );
    let body = |w: &mut MinigamesWorld, p| {
        w.execute(Command::ForceRespawn { target: p })
            .unwrap()
            .into_iter()
            .find_map(|e| match e {
                Effect::Spawn { equipment, .. } => equipment.map(|e| e.player_type),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(body(&mut w, a), "v20.player.playernojet");
    assert_eq!(body(&mut w, b), STANDARD_PLAYER);
    let mut bad = spec("Green", 2);
    bad.player_type = Some("someone:archetype/unknown".into());
    assert_eq!(
        w.set_teams(game, vec![bad], false, false).unwrap_err(),
        Error::UnknownContent
    );
}

/// The Mini-Game dialog has no fields for the bodies a game lets members
/// pick or whether it keeps a pick, so an owner's edit there keeps what an
/// Add-On set.
#[test]
fn the_dialog_keeps_the_bodies_rules_an_add_on_set() {
    let mut catalog = Catalog::minimal_vanilla();
    catalog.player_types.insert("v20.player.playernojet".into());
    let mut w = MinigamesWorld::new(catalog, PolicyMode::Internet, true).unwrap();
    let a = connect(&mut w, 1);
    w.execute(Command::Create {
        actor: a,
        color: 0,
        settings: Settings::default(),
    })
    .unwrap();
    let game = w.player(a).unwrap().game.unwrap();
    let rules = Settings {
        bodies: ["v20.player.playernojet".to_string()].into(),
        keep_chosen_body: false,
        ..Settings::default()
    };
    w.host_configure(game, rules).unwrap();
    let edit = Settings {
        title: "Renamed".into(),
        ..Settings::default()
    };
    w.execute(Command::Configure {
        actor: a,
        settings: edit,
    })
    .unwrap();
    let settings = &w.game(game).unwrap().settings;
    assert_eq!(settings.title, "Renamed");
    assert!(
        !settings.keep_chosen_body,
        "the dialog's default did not undo it"
    );
    assert!(settings.bodies.contains("v20.player.playernojet"));
    let unknown = Settings {
        bodies: ["someone:archetype/unknown".to_string()].into(),
        ..Settings::default()
    };
    assert_eq!(
        w.host_configure(game, unknown).unwrap_err(),
        Error::UnknownContent
    );
}

#[test]
fn addon_settings_capacity_rejection_does_not_publish_partial_changes() {
    let (mut w, game, _, [red, _]) = red_blue();
    w.set_addon_settings(
        game,
        (0..MAX_ADDON_SETTINGS)
            .map(|i| SettingChange {
                team: Some(red),
                key: format!("rules:key{i}"),
                value: Some(SettingValue::Int(1)),
            })
            .collect(),
    )
    .unwrap();
    let before = w.game(game).unwrap().clone();
    let game_change = SettingChange {
        team: None,
        key: "rules:game".into(),
        value: Some(SettingValue::Int(2)),
    };
    let overflow = SettingChange {
        team: Some(red),
        key: "rules:new".into(),
        value: Some(SettingValue::Int(3)),
    };
    assert_eq!(
        w.set_addon_settings(game, vec![game_change.clone(), overflow.clone()]),
        Err(Error::Capacity)
    );
    assert_eq!(w.game(game).unwrap(), &before);
    w.set_addon_settings(
        game,
        vec![
            game_change,
            SettingChange {
                team: Some(red),
                key: "rules:key0".into(),
                value: None,
            },
            overflow,
        ],
    )
    .unwrap();
    let after = w.game(game).unwrap();
    assert_eq!(after.addon_settings["rules:game"], SettingValue::Int(2));
    assert_eq!(
        after.teams.get(red).unwrap().addon_settings["rules:new"],
        SettingValue::Int(3)
    );
    assert_eq!(
        after.teams.get(red).unwrap().addon_settings.len(),
        MAX_ADDON_SETTINGS
    );
}

#[test]
fn held_join_and_long_respawn_roundtrip_and_reconfigure() {
    let mut catalog = Catalog::minimal_vanilla();
    catalog.limits.respawn_ms[1] = 999_000;
    let mut w = MinigamesWorld::new(catalog.clone(), PolicyMode::Internet, true).unwrap();
    let player = connect(&mut w, 1);
    let settings = Settings {
        hold_join_spawn: true,
        ..Settings::default()
    };
    w.execute(Command::Create {
        actor: player,
        color: 0,
        settings: settings.clone(),
    })
    .unwrap();
    let game = w.player(player).unwrap().game.unwrap();
    let held = w.player(player).unwrap().clone();
    let mut w = MinigamesWorld::restore(&w.save().unwrap(), catalog.clone()).unwrap();
    assert_eq!(w.player(player).unwrap(), &held);
    w.host_configure(
        game,
        Settings {
            respawn_ms: 999_000,
            ..settings
        },
    )
    .unwrap();
    assert_eq!(w.player(player).unwrap().life, held.life);
    w.hold_respawn(player, false).unwrap();
    let mut w = MinigamesWorld::restore(&w.save().unwrap(), catalog.clone()).unwrap();
    w.execute(Command::Respawn { actor: player }).unwrap();
    let LifeState::Alive { life } = w.player(player).unwrap().life else {
        panic!("respawn")
    };
    w.died(player, life, None).unwrap();
    let dead = w.player(player).unwrap().clone();
    assert_eq!(
        dead.life,
        LifeState::Dead {
            life,
            ready_at: w.tick() + manual_respawn_ticks(999_000)
        }
    );
    let restored = MinigamesWorld::restore(&w.save().unwrap(), catalog).unwrap();
    assert_eq!(restored.player(player).unwrap(), &dead);
}

#[test]
fn shared_server_games_roundtrip_without_admitting_an_exclusive_game() {
    let mut w = world();
    let first = w.host_create_shared(0, Settings::default()).unwrap();
    let claiming = w
        .host_create_shared(
            1,
            Settings {
                use_all_players_bricks: true,
                ..Settings::default()
            },
        )
        .unwrap();
    w.set_claims_bricks(claiming, true).unwrap();
    w.set_default_game(Some(first)).unwrap();
    assert_eq!(
        w.host_create(2, Settings::default()),
        Err(Error::ServerGame)
    );
    let restored = MinigamesWorld::restore(&w.save().unwrap(), Catalog::minimal_vanilla()).unwrap();
    assert_eq!(restored.games().count(), 2);
    assert!(restored.game(first).unwrap().shared && restored.game(claiming).unwrap().shared);
    assert_eq!(restored.default_game(), Some(first));
    assert_eq!(restored.resource_game(SERVER.account), Some(claiming));

    let mut exclusive = world();
    exclusive.host_create(0, Settings::default()).unwrap();
    assert_eq!(
        exclusive.host_create_shared(1, Settings::default()),
        Err(Error::ServerGame)
    );
    // An exclusive game cannot coexist with either shared game in snapshots.
    let mut snapshot: serde_json::Value = serde_json::from_slice(&w.save().unwrap()).unwrap();
    for index in [0, 1] {
        snapshot["games"][index]["shared"] = serde_json::json!(false);
        assert!(
            MinigamesWorld::restore(
                &serde_json::to_vec(&snapshot).unwrap(),
                Catalog::minimal_vanilla()
            )
            .is_err()
        );
        snapshot["games"][index]["shared"] = serde_json::json!(true);
    }
}

#[test]
fn reconfiguring_game_body_preserves_team_body_priority() {
    let mut catalog = Catalog::minimal_vanilla();
    let red_body = "v20.player.playernojet";
    let new_game_body = "v20.player.playerlightarmor";
    catalog
        .player_types
        .extend([red_body.into(), new_game_body.into()]);
    let mut w = MinigamesWorld::new(catalog, PolicyMode::Internet, true).unwrap();
    let a = connect(&mut w, 1);
    let b = connect(&mut w, 2);
    w.execute(Command::Create {
        actor: a,
        color: 0,
        settings: Settings::default(),
    })
    .unwrap();
    let game = w.player(a).unwrap().game.unwrap();
    w.execute(Command::Join { actor: b, game }).unwrap();
    let mut red = spec("Red", 0);
    red.player_type = Some(red_body.into());
    let (ids, _) = w
        .set_teams(game, vec![red, spec("Blue", 3)], false, false)
        .unwrap();
    w.assign_team(a, Some(ids[0])).unwrap();
    w.assign_team(b, Some(ids[1])).unwrap();
    // Actual session's prior Spawn receipt establishes team body.
    assert!(w.execute(Command::ForceRespawn { target: a }).unwrap().iter().any(|e| matches!(e, Effect::Spawn { equipment: Some(eq), ..} if eq.player_type == red_body)));
    let effects = w
        .host_configure(
            game,
            Settings {
                player_type: new_game_body.into(),
                ..Settings::default()
            },
        )
        .unwrap();
    assert!(effects.iter().any(|e| matches!(e, Effect::ApplyEquipment { player, equipment, change_player_type: false, .. } if *player == a && equipment.player_type == red_body)));
    assert!(effects.iter().any(|e| matches!(e, Effect::ApplyEquipment { player, equipment, change_player_type: true, .. } if *player == b && equipment.player_type == new_game_body)));
    for (player, expected) in [(a, red_body), (b, new_game_body)] {
        assert!(w.execute(Command::ForceRespawn { target: player }).unwrap().iter().any(|e| matches!(e, Effect::Spawn { equipment: Some(eq), ..} if eq.player_type == expected)));
    }
}

#[test]
fn initial_spawn_phase_survives_snapshot_and_retune_without_delaying_a_joiner() {
    let catalog = Catalog::minimal_vanilla();
    let mut w = MinigamesWorld::new(catalog.clone(), PolicyMode::Internet, true).unwrap();
    for _ in 0..600 {
        w.step().unwrap();
    }
    let player = connect(&mut w, 1);
    let settings = Settings {
        hold_join_spawn: true,
        ..Settings::default()
    };
    w.execute(Command::Create {
        actor: player,
        color: 0,
        settings: settings.clone(),
    })
    .unwrap();
    let game = w.player(player).unwrap().game.unwrap();
    let initial = w.player(player).unwrap().life;
    assert!(w.player(player).unwrap().initial_spawn_pending);
    let bytes = w.save().unwrap();
    // Current snapshots preserve phase even after the hold is lifted.
    let mut w = MinigamesWorld::restore(&bytes, catalog.clone()).unwrap();
    w.host_configure(
        game,
        Settings {
            respawn_ms: 5000,
            ..settings.clone()
        },
    )
    .unwrap();
    assert_eq!(w.player(player).unwrap().life, initial);
    w.hold_respawn(player, false).unwrap();
    let mut w = MinigamesWorld::restore(&w.save().unwrap(), catalog.clone()).unwrap();
    assert!(w.player(player).unwrap().initial_spawn_pending);
    assert!(w.execute(Command::Respawn { actor: player }).is_ok());
    assert!(!w.player(player).unwrap().initial_spawn_pending);
    // A real held death is different: normal respawn retuning still applies.
    let LifeState::Alive { life } = w.player(player).unwrap().life else {
        panic!("spawned")
    };
    w.hold_respawn(player, true).unwrap();
    let death_tick = w.tick();
    w.died(player, life, None).unwrap();
    w.host_configure(
        game,
        Settings {
            respawn_ms: 8000,
            ..settings
        },
    )
    .unwrap();
    assert_eq!(
        w.player(player).unwrap().life,
        LifeState::Dead {
            life,
            ready_at: death_tick + manual_respawn_ticks(8000)
        }
    );
    let mut w = MinigamesWorld::restore(&w.save().unwrap(), catalog.clone()).unwrap();
    assert!(!w.player(player).unwrap().initial_spawn_pending);
    w.hold_respawn(player, false).unwrap();
    assert_eq!(
        w.execute(Command::Respawn { actor: player }).unwrap_err(),
        Error::RespawnNotReady
    );
    // Older version-2 snapshots did not store initial phase. They remain
    // loadable without fabricating a distinction from arbitrary timestamps.
    let mut old: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    old["players"][0]
        .as_object_mut()
        .unwrap()
        .remove("initial_spawn_pending");
    let older = MinigamesWorld::restore(&serde_json::to_vec(&old).unwrap(), catalog).unwrap();
    assert!(!older.player(player).unwrap().initial_spawn_pending);
    assert_eq!(older.player(player).unwrap().life, initial);
}
