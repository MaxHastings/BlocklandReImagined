# Review: ui-screens (crates/ui/src/screens/, 29 files)

## Intent

This slice is the native screen layer: 29 implementations (~25,200 shipping
lines) mirroring v20's GUI dialogs — Brick/Print selectors (BSD/PSD),
Save/Load Bricks, admin and ranks, wrench tools and events, the mini-game
window, options, player list, the play/HUD overlay, splash, workshop, tune,
music, help, trust, console, environment. Screens are views over `Core`
models: host state arrives as `UiUpdate`s, player intent leaves as `UiAction`
requests, and each screen rebuilds its retained `View` from the models.

From scratch I would give every model a change signal (revision counter or
dirty flag) so screens rebuild only on change, keep one authority per fact,
and never rescan whole catalogs per update. Today several screens — mini-game
window, wrench, players, selector, saveload — instead re-derive "did anything
change" by cloning and deep-comparing entire models on every applied update.
Findings 1, 2, 6, 7, 8 all trace to that missing signal; the rest are
transition and hostile-data holes.

## Findings

### 1. [perf] [medium] [confirmed] Mini-game window hashes the whole mini-game model per update
`crates/ui/src/screens/minigame_window.rs:458-471` (called at `:2367`)

`MiniGameWindow::on_update` recomputes `Self::revision(core)` on every applied
update: it clones the entire `core.minigames` model (games, teams, members,
settings, addon_settings), zeroes scores/status, then `serde_json::to_vec` +
hashes the whole thing. `Ui::apply` dispatches `on_update` to every open
dialog on each update (`crates/ui/src/ui.rs:2658-2660`), and the client
applies `UiUpdate::PerfFrame` every frame while the perf overlay is visible
(`crates/client/src/app/mod.rs:1845-1849`) — so with the window open that is
a full-model clone + JSON serialization + hash per frame, plus one per
host-driven update during play. The model already carries a `revision`
counter, but the screen deliberately zeroes it because the host bumps it for
score changes too, and scores must not rebuild rows (`:456-457`) — so the
screen pays for the missing signal itself.
Root cause: no display-revision signal that excludes score-only changes.
Fix: hash only display-relevant fields (games/teams/settings) without cloning
the whole model, or have the host expose a `display_revision` bumped when
display state changes; the screen compares counters.
Deletes: the per-frame whole-model clone + serialization + hash.

### 2. [perf] [medium] [confirmed] Wrench dialogs rescan whole catalogs per update
`crates/ui/src/screens/wrench.rs:3235-3249` and `wrench.rs:1105-1109`

`WrenchEvents::on_update` clones the entire event catalog per update
(`editable_catalog(&core.events)` returns an owned `EventCatalog`,
`wrench.rs:1353`), deep-compares it to the stored copy, deep-compares
`self.datablocks != core.datablocks`, clones `core.hud.paint`, and allocates
`rule_teams(core)` (`wrench.rs:1270`) — every applied update while the events
dialog is open. `Wrench::on_update` runs the same whole-catalog datablocks
deep comparison per update (`:1105-1106`). The events catalog scales with the
edited brick's events; datablocks is the full datablock catalog. Same
no-change-signal root cause as finding 1.
Fix: revision counters on the events/datablocks models (the admin model
already has one); screens compare counters and clone/rebuild only on change.
Deletes: per-update catalog clones and deep comparisons.

### 3. [bug] [low] [confirmed] Splash underflows on a malformed Add-On speed range
`crates/ui/src/screens/splash.rs:127-128`

`falling.speed[1] - falling.speed[0] + 1` is u32 arithmetic (`speed: [u32; 2]`,
`crates/ui/src/api.rs:722`). An Add-On splash whose range has max < min
underflows: debug builds panic, release wraps. The view is built locally from
the installed Add-On package — `crates/client/src/splash.rs:137-141` copies
`f.speed` verbatim with no min<=max check on the traced path — and the splash
runs on the main menu at startup (`crates/client/src/app/render.rs:2463-2483`),
so one malformed Add-On panics the client before it reaches the game.
Add-Ons must not break the game (settled decision).
Fix: order the range when building the view (min/max + saturating arithmetic
in `step()`), or skip a malformed falling layer at load.
Deletes: the panic/wrap mode for hostile or broken Add-On data.

### 4. [bug] [low] [likely] Overwrite confirmation outlives the Save Bricks dialog
`crates/ui/src/screens/saveload.rs:477-488` (+ `:521-525`,
`crates/ui/src/screens/menus.rs:1188-1204`)

When the save name exists, `submit()` shows the overwrite confirmation and
returns without setting `pending` or calling `lock()`. `cancel()` (`:521-525`)
only checks `pending`, so Escape/close pops SaveBricks while the confirmation
box stays on the stack; its `Callback::OverwriteSave` (`menus.rs:1188-1204`)
re-issues `UiAction::SaveBricks { overwrite: true }` independently of the
dialog — confirming writes the file even after the player cancelled. Clicking
Save again while the box is open also stacks a second confirmation (the button
stays active).
Root cause: the confirmation is decoupled from the dialog's lifecycle.
Fix: set a confirming flag (or `pending`) before showing the box so cancel and
lock are gated and duplicate submits are ignored; or tie the callback to the
dialog instance so closing cancels it.
Deletes: the dangling-write path and duplicate boxes.

### 5. [bug] [low] [question] Rank key slice panics on a short host-supplied key
`crates/ui/src/screens/admin.rs:959`

`&r.key[..8]` panics if a rank key is shorter than 8 bytes. Keys come from the
host's admin snapshot; a correct host sends 64-char hex of the 32-byte
principal (verified: `crates/client/src/admin_ui.rs` builds keys as hex), so
only a buggy or hostile host can crash the client in the Admin Ranks dialog.
The client should not panic on host data.
Fix: `r.key.get(..8).unwrap_or(&r.key)`.
Deletes: the panic mode.

### 6. [perf] [low] [confirmed] Player list rebuilds every row per update
`crates/ui/src/screens/players.rs:418-419` (+ `:205-278`)

`Players::on_update` runs a full `refresh` per applied update: sort, rebuild
every row string, and a per-row linear scan of `core.minigames.members`
(`players.rs:245`) — O(players×members) per update while the list is open,
plus fresh strings for every row each time. Scale is bounded by max_players
(dozens at alpha), so today's cost is small; it is the same "rebuild what did
not change" pattern as findings 1-2.
Fix: rebuild rows only when the underlying models changed (counter or dirty
check).
Deletes: the per-update rebuild. Low priority at current scale.

### 7. [perf] [low] [confirmed] Selectors deep-compare whole catalogs per update
`crates/ui/src/screens/selector.rs:526-538` and `:792-811`

`BrickSelector::on_update` deep-compares the entire `core.bricks` catalog per
update (138+ stock bricks × 5 strings each; more with Add-Ons) — BSD is open
throughout building sessions, so this runs constantly. On a catalog change it
rebuilds `CatalogLayout::build` just to read `.tabs.len()` (`:530-533`), then
`build()` builds it again (`:92`). `PrintSelector::on_update` clones
aspect/prints/letters into `previous` and again after reload — four vector
clones plus deep comparisons per update (`:792-806`).
Fix: a catalog-changed flag set when `UiUpdate::Bricks` lands (the core already
remaps cart indices there) so the screen skips the comparison; cache the layout
build.
Deletes: the per-update deep comparisons and the double layout build.

### 8. [perf] [low] [confirmed] Save/load dialog clones its whole control tree per update
`crates/ui/src/screens/saveload.rs:545-547` (+ `:416-431`)

`SaveLoad::on_update` calls `refresh` per applied update: rebuilds the map list
(cloning every map name), clones every `save_files` entry, sorts, rebuilds all
row strings and the map menu. Then `lock()` walks the whole control tree and
deep-clones every `Control` merely to read its class (`saveload.rs:418`
`ctrl.clone()`). While the dialog is open that is a whole-tree clone plus row
rebuild per update; the tree is dozens of nodes, so it is moderate garbage
rather than a frame-rate risk.
Fix: read `self.view.node(n).ctrl.class` by reference instead of cloning, and
gate refresh on save-file/map model changes.
Deletes: the per-update whole-tree Control clone.

## Retained exceptions

- `menus.rs` ManualJoin hides the password field and sends an empty password —
  the comment documents that servers do not check join passwords yet; an
  explicit gap, not a silent approximation.
- `minigame_addons.rs:348-352` — typed settings are keyed by a stable
  `settingKey` stored on the control because incoming catalogs can reorder
  indexes mid-draft; I challenged the index-staleness window and the
  stable-key design closes it.
- `play.rs:181-183` — the HUD is rebuilt each frame in a bounded temporary
  view; documented as intentional, no detached controls accumulate.
- `wrench.rs:1094-1103` — the screen drops its own pending request when the
  host's event echo arrives for the same brick; reconciliation, host remains
  authoritative.
- `environment.rs` — the 250 ms idle live-send debounce deliberately does not
  advance `sent_revision` when blocked, so it retries; documented intent.
- `selector.rs:837-862` — the literal filename-to-accelerator table looks
  hardcoded but is v20's exact mapping (fidelity reference).
- `saveload.rs:88-92` — FastLoad pref hidden with a comment that native
  loading has no brick-ghosting equivalent.

## Coverage

One line per slice file; `partial` ranges are physical lines read. Unread
portions are `#[cfg(test)]` modules only (shipping code fully read everywhere).

crates/ui/src/screens/addons.rs	full
crates/ui/src/screens/admin.rs	full
crates/ui/src/screens/avatar.rs	full
crates/ui/src/screens/colorwarn.rs	full
crates/ui/src/screens/console.rs	full
crates/ui/src/screens/environment.rs	full
crates/ui/src/screens/help.rs	full
crates/ui/src/screens/host_colorsets.rs	full
crates/ui/src/screens/menus.rs	full
crates/ui/src/screens/minigame_addons.rs	full
crates/ui/src/screens/minigame_window.rs	full
crates/ui/src/screens/minigames.rs	full
crates/ui/src/screens/mod.rs	full
crates/ui/src/screens/modes.rs	full
crates/ui/src/screens/music.rs	full
crates/ui/src/screens/name.rs	full
crates/ui/src/screens/options.rs	partial 1-4000
crates/ui/src/screens/panel.rs	full
crates/ui/src/screens/perf.rs	full
crates/ui/src/screens/play.rs	full
crates/ui/src/screens/players.rs	full
crates/ui/src/screens/report.rs	full
crates/ui/src/screens/saveload.rs	full
crates/ui/src/screens/selector.rs	full
crates/ui/src/screens/splash.rs	full
crates/ui/src/screens/trust.rs	full
crates/ui/src/screens/tune.rs	full
crates/ui/src/screens/workshop.rs	full
crates/ui/src/screens/wrench.rs	partial 1-3280
