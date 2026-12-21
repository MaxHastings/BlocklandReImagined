# 2026-12-21 Shared driving and rotation evidence

Based on fetched main `8ebd7c1a2` and the existing generalized driver
changes on `feat/generalized-driver`. See the
[driver contract](../architecture/npc-driving.md) for ownership and invariants.

The run-up estimator, overshoot check and landing sweep now share the same
reserve. The preview needs evidence of road beyond its own destination.
A changed reserve invalidates the cached estimate. Bend and passing previews
use the same remaining path after skipped vertices. Coasting cannot spend
room needed for braking at a bend, traffic or a stop. Seeded yaw damping
replaces periodic steering noise. Positive pace now means later braking.

The gunner regression was an accepted trade. At tick 354 the shooter priced
89.69 enemy and 5.02 allied damage. The driver took 14.77 at 359. Seat
placement already carries chassis velocity into player state. Removed the
duplicate vehicle snapshot and vetoed predicted harm to allied occupants
of the shooter's vehicle, including off-aim and overshoot paths. Preserve
ordinary allied damage pricing elsewhere.

## Converted kart probes

Extended the existing external kart case in `bot_racing`. The synthetic car's
10-unit gap let the kart reach the flat. At 20 units first contact was at
Z −34.45, too near the end to exclude nose contact with the flat. At 22
the whole nose was still over the slope. Use each definition's actual
forward extent. The unreachable catch remains a separate stop check.

The four-unit ramp exposed two independent failures on the eight-unit gap.

1. The driver abandoned a pitching kart before touchdown. At tick 870 it
   was past 60 degrees, falling at 10.9 units/s and moving forward at 20.8.
   Wait for low speed before declaring a wheeled vehicle overturned.
   The unassisted landing recovered by tick 945 and the driver finished.
2. The same launch with a parked car at Z −21 initially looked clear.
   The kart braked too late and crossed Z zero still travelling at 10.71
   horizontally. An initial attempt swept the whole possible landing
   interval for support. It passed the probes but stalled all three
   Cavern Cross drivers at 15/82. Piper rejected liquid 25 units before
   the lip. Removed that requirement. Only check for vehicles at deck
   height across the additional range implied by braking. Keep support
   and hull checks on the actual forecast. Deck height is an estimate
   on slopes, and a moving vehicle can still change course.

The controller now consumes a typed crossing result. Diagnostic wording
cannot control steering, edge braking or retirement of a failed approach.

## Reproduction and diagnostic coverage

- The environment variables were unset. This machine's private staged root
  is `target/ramp485/center/input/content`. Set `BRI_SPEEDKART_CONTENT` there
  and `BRI_KART_VEHICLES` to its `speedkart-pack/speedkart-karts/assets/vehicles.json`.
  These ignored inputs can disappear with build output cleanup.
- [bot_probe](../../crates/sim/tests/bot_probe.rs) covers loading, brick
  placement, resident bots and a separate Red Raceway preview.
  [The rotation kit](2026-12-15-speedkart-rotation.md) exists under
  `target/race485/tour/driverkit`. Its audit.py expects the original pack
  and stages three bays. Its dashboard assumes three racers. Do not pass
  the already modified preview to that script.
- For the newer directions, temporarily copy the private
  `target/ramp485/harness/ramp485.rs` to a fresh sim integration-test name.
  Build with `cargo test --locked -p bri-sim --test driver_rotation_local --no-run`,
  remove the temporary source, then run that executable with
  `race_drivers --nocapture` per slug. Capture stderr and stdout as UTF-8.
  The harness supports 1–6 rivals. Grid changes alone do not vary owner seeds.
  Eight drivers and independent seed variation need harness work.
- [analyze_driver.py](../../tools/analyze_driver.py) reads these logs.
  Run `python tools/analyze_driver.py LOG [LOG ...]`. At 30 ticks per sample
  the last grounded speed, air time and first contact are estimates.
  Wheel contact can be a bounce. Steering reversals include deliberate
  corners. Obstacle counts cannot distinguish other karts from scenery.
- [bot_vehicle_routes](../../crates/chaos/tests/bot_vehicle_routes.rs) needs
  a saved match and report path. The match analysis and rendering scripts
  in tools cover wider team behavior. Vehicle tests `speedkart_traction`,
  `speedkart_pack` and the local tire diagnostics isolate chassis behavior.
  This pass changed no tire forces or content.

## Three-rival sample

Used `BRI_RIVALS=3`, `BRI_STEPS=41000` and `BRI_COURSE` per row with the
center routes. All 12 entrants started. The final traffic-only sweep
restored the initial four outcomes and every driver's best direction
after the intermediate Cavern Cross regression. These runs compare
iterations on the branch. They are not a controlled comparison to main.
Only the host's mounted finish with matching progress and tick counts.

| Slug | Result | Evidence |
| --- | --- | --- |
| red-raceway | Piper finished in 163.925 s | 91/91, others 88/91. All three regained contact after direction 86. |
| cavern-cross | Timeout | 47, 46 and 25 of 82. Two cleared 25. The leaders recorded 375 and 172 obstacle samples at their final directions. A previous run finished, so repeatability remains open. |
| hydro-plant | Survival | All reached 5/82. Piper first reported flat-runs-on at tick 4140, Z −274.94, speed 25.03, then stopped near −303.4 before the −307 marker. |
| descent | Survival | All reached 29/96. Two predicted no touchdown, with traffic also blocking the approach. |

Next compare isolated and crowded approaches. Check all three lane rays
at Hydro Plant's cube and wedge seam before changing the lip or its
tolerance. Identify the blocking hull and retreat path at Cavern Cross.
Compare measured takeoff velocity and landing geometry on Descent.
The four-course sample does not support expanding to an 18-course matrix
yet. No interactive, network or human feel acceptance.

## Scoped verification

Changed-file rustfmt with edition 2024 and skip_children, plus
`git diff --check`, passed. The following checks passed with the private
vehicle catalog set as above. Cargo reported incremental hard-link
fallbacks during test builds. The private probe separately warned about
an unused import. No private source or assets were added to Git.

```powershell
cargo test --locked -p bri-chaos --test bot_racing --test bot_interactions --test bot_physical_objectives --test bot_physics_interactions --no-fail-fast -- --include-ignored --test-threads=2
cargo test --locked -p bri-sim --lib
cargo clippy --locked -p bri-sim -p bri-chaos --lib --test bot_interactions --test bot_racing --test bot_physical_objectives --test bot_physics_interactions -- -D warnings
```

69 integration passes and 564 library passes with five existing ignores.
The saved-world diagnostic had no `BRI_DRIVE_WORLD` and returned early
in the initial run. Excluded it from the counts. The initial 4,500-tick
Red Raceway smoke run correctly failed the finish assertion as a prefix.
Checked the analyzer against that prefix and all 12 initial driver records.
