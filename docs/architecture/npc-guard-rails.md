# NPC guard rails

What must keep working when NPC behaviour changes, whatever the change is for.
Read this before changing bot code for one game mode, such as SpeedKart racing.

## The rule

A racing or mode-specific feature may add guidance. It must not become a
requirement. A bot on a map with no authored routes, nodes or road behaves as
well as it did before.

## What must keep working

1. **Vehicles without authored routes.** In team deathmatch and CTF, bots get
   into a nearby vehicle, drive it, crew its gun and shoot. A missing
   predefined route never stops a bot driving.
2. **Routes across floors.** Bots reach an enemy or objective on another floor
   by stairs, ramps and roofs.
3. **Jumps and other moves.** Bots jump gaps and ledges, crouch through
   openings, swim and jet where the body can.
4. **The maps it is played on.** Deathmatch and zombie games on Afghanistan DM
   and CTF on ACM City play at least as well as before.

## Automatic checks

Run from the repository root:

```sh
cargo test --release --locked -p bri-sim --lib -- bots::
```

```sh
cargo test --release --locked -p bri-chaos --no-fail-fast --test bot_brain --test bot_builder --test bot_carryable_ctf --test bot_carryable_objectives --test bot_creator_acceptance --test bot_creator_adversarial --test bot_creator_heldout --test bot_extras --test bot_gauntlet --test bot_guard_offers --test bot_hardening --test bot_interactions --test bot_knowledge --test bot_navigation_spike --test bot_objective_rest --test bot_objectives --test bot_perception --test bot_physical_objectives --test bot_physics_interactions --test bot_racing --test bot_routes --test bot_search_objectives --test bot_soccer_match --test bot_soccer_teams --test bot_tactics --test bot_team --test bot_windup --test bot_work_counts --test turret_seats --test gun_seat_fire
```

```sh
cargo test --release --locked -p bri-chaos --test bot_gauntlet all_dials_on -- --ignored
```

They all use invented content, so they need no game files. What covers what:

| Guard rail | Where | Examples |
| --- | --- | --- |
| Vehicles | `bot_gauntlet`, `bot_interactions`, `bot_routes`, `turret_seats` | `vehicles_are_driven_and_crewed_in_a_team_deathmatch` (a car and a tank per team, no routes), `a_jeep_on_a_hill`, `unfamiliar_reordered_seats_form_crews_drive_and_fire_their_actual_weapon`, `a_driver_runs_down_an_enemy_who_sidesteps_inside_its_turning_circle` |
| Driving jumps | `bot_racing` | `a_driver_jumps_a_gap_and_reaches_the_finish`, `a_driver_brakes_when_the_same_ramp_cannot_reach_the_far_side` |
| Floors | `bot_gauntlet`, `bot_routes`, `bri-sim` | `a_flag_above_four_full_floors_requires_a_stairwell`, `a_melee_bot_keeps_pursuing_a_visible_enemy_on_a_roof`, `a_partial_stair_route_counts_rise_without_requiring_horizontal_distance` |
| Jumps on foot | `bot_routes`, `bot_brain` | `a_bot_jumps_crouching_through_a_window_up_a_wall_to_reach_its_enemy`, `a_bot_crawls_through_a_low_gap`, `a_walker_swims_across_deep_water_to_reach_its_enemy` |

Do not loosen an assertion or a gauntlet threshold to make a change pass.

## What nothing automatic covers

- **No test loads a real saved match.** Nothing checks that bots use tanks on
  Afghanistan DM, or play CTF on ACM City.
- `bot_deathmatch_stress` runs a few seconds on the bundled Afghanistan DM and
  only checks that no bot step fails.
- A walking jump across a gap from one platform to another has no scenario of
  its own.
- The tower CTF and zombie climbing tests need private saves and are skipped by
  every ordinary run.

## Manual checks on real saves

These need generated content and saves that are not in the repository. Ask
Maxwell for the saves. They are for testing: do not tune bots around them.

`bot_watch` plays a save headless and reports stuck, circling and falling bots.
Run it on the branch and on `main` with the same settings and compare:

```sh
BRI_WATCH_SAVE=<save>.world.json BRI_WATCH_SETTINGS=<settings.json> \
BRI_WATCH_SLOT=<preset> BRI_WATCH_CHOICES=<add-on-choices.json> \
BRI_WATCH_SECONDS=180 BRI_WATCH_OUT=<folder> \
cargo test --release -p bri-chaos --test bot_watch watch_bots_play_a_real_save -- --ignored --nocapture
```

`settings.json` and `add-on-choices.json` are your own, from the game's data
folder. Then play both modes and check by eye that bots take the tank and fight,
and that they climb to you.

## Results on main

At e399321e7 (2026-12-22) the `bri-sim` command passed 256 with 1 ignored, and
`all_dials_on` passed. The `bri-chaos` command passed 263, ignored 13 and
**failed 2**, which also fail at c105222bd:

- `bot_soccer_match::the_shipped_soccer_save_loads_a_ready_match`
- `bot_soccer_teams::recipe_goals_bots_contest_one_ball_score_and_play_on_after_the_reset`

A change is judged against those: no new failure.
