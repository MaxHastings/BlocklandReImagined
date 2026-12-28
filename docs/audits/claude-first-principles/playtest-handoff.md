# Playtest handoff — audit candidate (v0.5.2-preview.1)

For Maxwell's careful human playtest. This is the gate; nothing here is merged
or released. The candidate is the PR #531 branch build with the audit's
verified fixes. The packaged `server/slayer.rhai` and `server/ctf.rhai` now
carry the Slayer fly-through and CTF stuck-flag fixes below (updated
surgically after review — the full import pipeline is blocked; see
`docs/progress/2026-12-27-slayer-ctf-packaged-fix.md`).

## Launch

1. Open the staged folder (staged by `tools/package_playtest.ps1` into `dist/`):
   `BlocklandReImagined-v0.5.2-preview.1-windows`.
2. Double-click `Launch.cmd` (or run `Launch-Playtest.ps1`). It starts
   `bri-client.exe --run .\content` and writes `logs/client-*.stdout.log` /
   `.stderr.log` beside the folder (or under `%LOCALAPPDATA%\BlocklandReImagined\logs`).
3. The game opens with the content beside it. Settings and saves live in the
   per-user folder, so a newer build finds them.

If Windows shows "Windows protected your PC", choose "Run anyway" — the package
is unsigned (no code-signing certificate in this environment).

## What changed in this candidate (what to watch)

**Correctness fixes from the audit triage (the priority list):**

- **Main menu / splash.** A malformed Add-On snow layer (its speed max below its
  min) used to underflow and crash the client on the main menu before the game.
  The range is now ordered, so a bad Add-On can't break the menu. Watch: the
  splash and main menu open cleanly even with the Add-On list present.
- **Slayer fly-through.** During the fly-through intro a time-ended round used to
  run the victory checks on the previous round's stale clock and could
  fly→end→reset loop with "won this round" messages while nobody plays. The
  victory checks now wait until the round is actually running. Watch: the
  fly-through camera plays out and the round starts cleanly; no spurious
  "won this round" during the intro.
- **Capture the Flag.** A flag carried by a player who disappears (removed bot,
  or a peer dropped before the leave event drained) used to stay "carried"
  forever — the stand empty, no drop, nothing reclaims it until the round reset.
  It now goes back to its stand. Watch: disconnect a flag carrier (or let a bot
  carrying a flag be removed) and the flag returns to its stand.
- **Audio at join.** A crafted sound file with a huge declared frame count used to
  abort the client at join; the pre-allocation is now bounded. Watch: joining a
  host with Add-On sounds does not crash.
- **Build gate.** A bare `passed/<sha>` receipt (keyed by nothing) could let a
  commit reuse a stale pass; only the keyed toolchain+content record does now.
  (Tooling; not gameplay.)

**Earlier batches (no-regression checks):**

- **Voice chat.** The server's voice refresh was cut so an idle host with no
  voice policy stops rebuilding per-peer state, and the cut now checks each
  peer's held state. Watch: mute/unmute, a player joining while voice is off,
  and proximity voice still routing correctly when voice is on. No intended
  behaviour change; this is a no-regression check.
- **Mirrors / reflective water with sun shadows.** A mirror that fits its own
  sun shadow used to wipe the player's whole kept-shadow cache every frame; it
  now evicts only the layers it draws. Watch: reflection quality and shadow
  correctness on water/glass with the sun on. No intended visual change.
- **Building with the wrench.** An edit now refreshes collisions only when the
  brick's collision actually changed (paint/name/event edits cost no physics
  pass). Watch: toggling a brick's collision on/off still updates physics
  immediately; painting/naming a brick never breaks or freezes collision.
- **Vehicle power/spin/stereo (only if an Add-On uses them).** These ops are
  now gated by ownership (spawned/own-kind/rider/owner/admin/build-trust). No
  stock content uses them, so this is invisible unless a gamemode Add-On drives
  them.
- **Resume on reconnect.** Retained as intended: reconnecting respawns at a
  spawn point (v20 behaviour); identity, owner number and kept-world changes
  survive. Not a change to test, but note it if a re-log surprises you.

## General alpha checks (the standing contract)

- First map/server load in a fresh process: target ≤ 5 s to playable control;
  repeated loads ≤ 3 s. (These are targets, not a claim current loading meets
  them — log phase timings if slow.)
- Ordinary integrated gameplay: join, build, drive, shoot, save, reload.
- No crash on the maps in the content's Add-On list.

## Known fallbacks (expected, not regressions)

`bri-client --check` reports 227 fallbacks (unadapted items, missing baked
light volumes for some night maps, default surfaces). These are documented
content-adaptation gaps, recorded in `%LOCALAPPDATA%\BlocklandReImagined\logs\fallbacks.json`.
They are not caused by this candidate.

## Report

Playtest acceptance is yours. Record what you tried and what you saw; the
audit stays incomplete until your playtest gate is satisfied. Do not merge on
the strength of headless checks alone.