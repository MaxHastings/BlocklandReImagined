# Review: ui-core

## Intent

`crates/ui` is the native UI: converted v20 layouts, fonts and art (`schema`/`pack`)
rendered through a retained control tree with Torque resize rules (`view`), a
renderer-neutral draw list and wgpu backend (`draw`/`gpu`), the one ML markup
parser (`ml`/`text`/`fallback`), content-free interaction state machines
(`models`: HUD, chat, selector, wrench, events, admin, environment, minigames,
perf), and a typed host boundary (`api`, `ui`: request/answer, session tokens,
prefs, binds, profiles). From scratch I would keep the layering (data layouts →
view → draw list → renderer; models with no content dependency; host-owned
persistence and authority). It mostly earns its existence; the findings below are
stale state across sessions, unbounded growth, and recurring per-frame cost.

Settled decisions respected: name-matching capability policy, UI-pack-as-one-slot,
HUD-in-Rust and the converted-layout identity are covered by
`docs/audits/platform-door-closers.md` (§11, "Minecraft GUI mod") and are not
re-reported here.

## Findings

1. **[bug] [medium] [confirmed]** `crates/ui/src/ui.rs:620` (`Core::reset_session`)
   never clears `trust_invites` (field at `ui.rs:443`, filled at `ui.rs:2472-2477`).
   Scenario: player A trusts-invites B; B disconnects (or is dropped) without
   answering; B joins a new server. `screens/trust.rs:19` shows
   `trust_invites.last()` and `answer()` (`screens/trust.rs:45-53`) re-opens the
   dialog while the list is non-empty, so B sees the dead server's invitation in
   the new session and answering sends `AnswerTrustInvite { from }` naming a
   player id the new host never issued. The host revalidates (no authority loss),
   but the player is shown a stale dialog and a confusing refusal. Fix: add
   `self.trust_invites.clear();` to `reset_session` (alongside `talking.clear()`);
   deletes nothing else.

2. **[perf] [medium] [confirmed]** `crates/ui/src/view.rs:536-567`:
   `clear_children`/`detach` un-parent nodes but never free them ("nodes stay
   allocated but detached"); every rebuild `insert`s fresh nodes (`view.rs:462`).
   Concrete scale: the brick selector rebuilds its search results on every
   keystroke (`screens/selector.rs:151-157` calls `clear_children` then refills);
   a catalog with hundreds of matches leaks hundreds of `Node`s (each a `Control`
   with several `String`s plus a `NodeState` with six `Vec`s and two `HashMap`s)
   per keystroke, unbounded while the dialog stays open. Same mechanism in
   `screens/wrench.rs:1739`, `tune.rs:279`, `avatar.rs:197,917`,
   `minigame_addons.rs:370`, `minigame_window.rs:1530` (per host refresh).
   Fix: recycle — keep a free list of detached ids and have `insert` reuse them,
   or `nodes.truncate` when the detached tail is contiguous and nothing holds an
   id above it. Deletes the retain-forever comment and the leak.

3. **[perf] [medium] [confirmed]** `crates/ui/src/fallback.rs:77-93`:
   `Faces::covering` opens candidate font files until one covers the character;
   for a character *no* font covers it, it opens and `Mmap`s (leaked for the
   process, `fallback.rs:103-107`) and parses *every* remaining candidate — up to
   `MAX_FONT_FILES` = 2048 files (`fallback.rs:64`) — just to return `None`.
   Scenario: a server (or any player) sends one exotic symbol in chat; the first
   uncovered character pays a full font-folder open/parse, and every distinct
   uncovered character re-enters `covering` (the `FallbackCache` in
   `pack.rs:143` caches per character, not the exhaustion). Hostile input turns
   this into repeated disk I/O and address-space growth on the UI thread.
   Fix: remember "no face covers anything" once the candidate list is exhausted
   (a `bool` on `Faces`) and skip re-opening; optionally cap files opened per
   query. Deletes the repeated-scan cost.

4. **[perf] [low] [confirmed]** Recurring per-frame/per-event allocation and
   overdraw in the text path:
   - `crates/ui/src/text.rs:179` allocates a `String` per glyph per frame
     (`TexKey::FontSheet(self.id.to_string(), …)`), and
     `crates/ui/src/gpu.rs:710` clones the `TexKey` (another `String`) again per
     image command per frame. HUD/chat/print text redraws every frame: hundreds
     of small allocations per frame at 60 fps. Fix: inter font id as
     `Rc<str>`/index, or intern `TexKey`s in the pack.
   - `crates/ui/src/view.rs:1961-2055` (`draw_list`) iterates *every* row of a
     text list each frame, measuring and placing every glyph of every row even
     when the row is outside the scroll clip (the clip check happens inside
     `dl.image`, after `placed()` lookups). `GuiConsole` already culls to the
     visible rows (`view.rs:2098-2102`). A 1024-row server/map list is ~40k glyph
     lookups per frame. Fix: cull list rows to the visible band like
     `draw_console` does.
   - `crates/ui/src/prefs.rs:24` (`norm`) allocates a `String` per pref read;
     `Ui::handle_input` reads ~10 prefs per `MouseDelta` via `mouse_settings`
     (`ui.rs:2767`) and `profiles.rs:393` clones two strings per layer lookup
     (`command_for_key`, per key press). Low scale; fix by comparing normalized
     names without allocation or caching the mouse settings per revision
     (`Prefs::revision` already exists for exactly this, `prefs.rs:10-13`).

5. **[design] [low] [confirmed]** Duplicated operation enum:
   `crates/ui/src/api.rs:1888-1904` (`MiniGameOperation`) and
   `crates/ui/src/models/minigames.rs:5-21` (`Operation`) are the same 13
   variants, hand-mapped 1:1 at `crates/ui/src/ui.rs:757-772` and used
   interchangeably in `Pending::MiniGame`. Two names for one concept guarantee
   drift when an operation is added. Fix: delete one (the models one is only
   used for the `can`/`can_on` gates) and use the api enum everywhere; deletes
   the mapping block.

6. **[design] [low] [likely]** Second source of truth for server defaults:
   `crates/ui/src/models/admin.rs:110-148` (`AdminOptions::default`: port 28000,
   brick_limit 256000, quota values, "as `bri_admin::ServerSettings::default`")
   mirrors `crates/admin/src/lib.rs:384` and friends. `bri-ui` cannot depend on
   `bri-admin` today, so the numbers are copied with a comment. Any change to a
   v20 default in `bri_admin` silently diverges here (Options shows and round-trips
   the wrong default). Fix: move the shared defaults into a crate both depend on
   (e.g. `bri-content` or a small `server-settings` crate), or require the host
   snapshot to always carry `options` and treat the UI default as display-only.

7. **[bug] [low] [question]** `crates/ui/src/view.rs:2386-2398`:
   `refilter_popup` builds `popup_shown` from the *current* `state.items` but
   then indexes `self.popup_keys` — built once at `open_popup`
   (`view.rs:2234-2247`) — with those indices. If a host refresh replaces a
   popup's items with a shorter list while its dropdown is open,
   `self.popup_keys[*i]` panics (index out of bounds) or highlights the wrong
   row. I did not trace a shipped screen that refreshes an open popup's items,
   so this is `question`; the fix is cheap either way: rebuild `popup_keys`
   inside `refilter_popup`, or bounds-check.

8. **[perf] [low] [confirmed]** `crates/ui/src/ui.rs:1526-1542` (`wheel_scroll`
   while `zoom_on`): every wheel notch does `prefs.set`, a full `save_settings()`
   (clones the whole `Settings` — favorites, avatar, profile binds —
   `ui.rs:1021-1028`) and queues a `SaveSettings` action; a fast spin of the
   `NUM_WHEEL_STEPS` cap queues up to 10 full-settings writes per gesture, each
   a host persistence round trip. Fix: coalesce (set the pref per notch, send one
   `SaveSettings` per frame or on release).

9. **[design] [low] [confirmed]** Vanilla search vocabulary baked into the
   engine: `crates/ui/src/models/events.rs:27-61` (`event_aliases`) hardcodes a
   table of v20 event names → search hints ("onActivate" → "click activate
   button use", …). Unknown/Add-On names get no hints (`_ => ""`), so the
   discoverability the table buys is vanilla-only, and adding a hint requires an
   engine change — the name-keyed policy the platform principles push to package
   data. Fix: let the event catalog carry the hint (a field on `EventInputInfo`/
   `EventOutputInfo` the host fills from the package), and delete the table.

10. **[bug] [low] [likely]** `crates/ui/src/models/events.rs:377` and `421`:
    output parameters are silently truncated to 4 (`specs.iter().take(4)`). An
    Add-On output registering more than four parameters shows and sends only the
    first four (`to_send` sends what the row holds), so editing such a row
    silently drops the rest — the opposite of the `Preserved` rows' round-trip
    promise (`events.rs:1-5`). If 4 is the true contract, the catalog should say
    so and refuse/warn; otherwise drop the `take(4)`.

11. **[dead] [low] [confirmed]** `crates/ui/src/ui.rs:1454-1465` (`SLOTS`) and
    `crates/ui/src/profiles.rs:90-99` (`building_command`) each list the ten
    `useFirstSlot`…`useTenthSlot` commands, and `models/hud.rs:15`
    (`NUM_BRICK_SLOTS`) counts them again. Three lists that must agree forever.
    Fix: one const slice of the ten command names used by both.

## Retained exceptions

- `models/chat.rs:119-145` — `visible()` shows at most `max_lines - 1` lines in
  displayLatest: replicates the v20 loop, documented and tested (`chat.rs:229`).
- `models/hud.rs:586-604` — `use_bricks` deliberately deviates from v20 (key 1
  picks the first brick, not the current slot): documented product decision with
  rationale and test.
- `ui.rs:1043-1054` — `Core::is_admin` merges snapshot, connection flag and
  local-host: the comment names why three sources exist during the snapshot
  gap; host still rechecks.
- `models/hud.rs:734-757` — `server_set_active_*` vs `apply_active_*`: the
  legacy scripted-use path and the authoritative view-model path are split on
  purpose (echo vs no-echo), documented and tested (`hud.rs:1337`).
- `gpu.rs:93-99` — the fragment shader always runs the filtered `textureSample`
  before the sharp branch: keeps derivatives in uniform control flow; deliberate.
- `ml.rs:30-45` — the hard caps (64 KB source, 1024 tags, 512 lines, 64
  bitmaps): markup comes from untrusted servers/saves; bounded by test
  (`ml.rs:1259`).
- `fallback.rs:103-107` — leaked `Mmap`s: intentional, address space not memory
  (comment), bounded by `MAX_FONT_FILES`.
- `models/disconnect.rs:49-107` — substring matching over transport/close text:
  brittle against quinn formatting, but unknown text passes through unchanged
  and the raw reason stays in the log; bridges a format the UI cannot own.
- `binds.rs:195-204` — bare-key modifier fallback in `command_for_key`: Torque
  semantics so held Shift (crouch) does not block movement binds; tested.
- `testing.rs` / `testing/screens.rs` shipping as `pub` library modules: the
  four probe binaries and headless tests drive real screens with these
  fixtures; invented content only.

## Coverage

```
crates/ui/src/api.rs                          full
crates/ui/src/bin/controls_probe.rs           full
crates/ui/src/bin/ml_text_probe.rs            full
crates/ui/src/bin/ui_gallery.rs               full
crates/ui/src/bin/ui_runtime_probe.rs         full
crates/ui/src/binds.rs                        full
crates/ui/src/draw.rs                         full
crates/ui/src/fallback.rs                     full
crates/ui/src/geom.rs                         full
crates/ui/src/gpu.rs                          full
crates/ui/src/input.rs                        full
crates/ui/src/lib.rs                          full (not in slice; read for module map)
crates/ui/src/ml.rs                           full
crates/ui/src/models/admin.rs                 full
crates/ui/src/models/chat.rs                  full
crates/ui/src/models/disconnect.rs            full
crates/ui/src/models/environment.rs           full
crates/ui/src/models/events.rs                full
crates/ui/src/models/hud.rs                   full
crates/ui/src/models/minigames.rs             full
crates/ui/src/models/mod.rs                   full
crates/ui/src/models/perf.rs                  full
crates/ui/src/models/selector.rs              full
crates/ui/src/models/wrench.rs                full
crates/ui/src/pack.rs                         full
crates/ui/src/prefs.rs                        full
crates/ui/src/profiles.rs                     full
crates/ui/src/schema.rs                       full
crates/ui/src/testing.rs                      full
crates/ui/src/testing/screens.rs              full
crates/ui/src/text.rs                         full
crates/ui/src/ui.rs                           full
crates/ui/src/view.rs                         full
```

Note: several slice line counts understate the files (e.g. `models/hud.rs`
listed 931, actual 1439; `view.rs` listed 3570, actual 3623; `ui.rs` listed
3501, actual 3921). Every listed file was read to its real end.