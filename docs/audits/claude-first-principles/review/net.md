# Review: net slice

## Intent

The slice is everything that moves the game between machines and sets a host
up: the QUIC server (`server.rs`) and client (`client.rs`), the one wire format
(`codec.rs`, `protocol.rs`, `wire.rs`, `stream.rs`, `replica.rs`), join and
reachability (invite, address codes, UPnP, NAT-PMP, STUN, discovery, the
rendezvous join-code service with hole punching and a relay), host session
setup shared by client-host, dedicated server and replay (`host_setup.rs`,
`map_content.rs`, `dedicated.rs`, `content_identity.rs`, `recovery.rs`,
`replay.rs`), administration state (`admin`, `admin_store`), and the probes and
test fixtures around them. From scratch I would design the same shape: one
authority loop owning the session, one per-peer ordered reliable stream plus
unreliable batched datagrams, change-driven replication with distance-ranked
pose rates, certificate pinning with an optional identity key, and package
downloads decided by content hash. That shape is present and mostly earned.
The findings below are mostly edge transitions, per-tick cost and failure
recovery, not the architecture.

## Findings

### 1. [bug][medium][question] A resumed player respawns at a spawn point, not where they were — `crates/net/src/server.rs:2263`

The resume path iterates `spawn_points` and calls
`recorder.resume_verified(&mut session, owner, *spawn, ...)`, so a player whose
network dropped mid-build comes back at a spawn point and loses their position,
velocity and any carried state the session kept for the old body. The fresh-join
path (`:2273`) does the same, which is right; resume is a different transition.
I could not find in this slice (or in the session calls traced) any intent to
restore the dropped position, and `Client::kept_bricks` (`client.rs:943`) shows
the client expects continuity of the world it kept. Question because the
session's `resume_verified` may deliberately reset the body and the v20
reference behaviour was not traced here. If resume-in-place is the intended
experience, the ticket needs the owner's last pose; if spawn-resume is intended,
it should be said to the player ("you rejoined at spawn"). Smallest fix: pass the
owner's last known feet into `resume_verified` or state the reset in the join
notice. Deletes nothing.

### 2. [perf][medium][confirmed] `VoiceRouting::refresh` rebuilds per-peer context every 120 Hz wake — `crates/net/src/server.rs:1625-1650, 2363`

`refresh` builds a full `BTreeMap` of `(generation, session.voice_context(id))`
for every peer, and collects `stale_speakers` (`:2366`), on every ticker wake —
120 times a second — before its early-out compares against the previous map.
The early-out (`:1630`) only fires after the whole map is rebuilt. With 64
players that is ~7,700 `voice_context` calls and one map allocation per second
of wakeups even when `session.voice_chat()` is false and nothing changed. The
scale that matters: this runs on the authority loop between ticks. Fix: gate on
`!session.voice_chat() && self.sources.is_empty() && self.sent.is_empty()`
before building, or drive refresh from a change signal instead of the wake.
Deletes the per-wake map build in the common case.

### 3. [perf][low][confirmed] `StateStream::interval` clones every pose twice and rescans — `crates/net/src/stream.rs:235-269`

Each interval (40 Hz): `poses(&session)` already produced owned `PlayerState`s;
`:266-269` clones every one again into `previous`, and `decide` clones again on
send. The four `retain` calls (`:235-243`) are O(entries × players): the
`remote` map holds up to viewers×players entries (4096 at 64 players), each
scanning all poses — ~262k owner comparisons per interval (~10M/s at 64
players). Fix: keep `previous` as the set of owners whose pose changed
(compared once against the owned poses), and index live ids once per interval
instead of rescanning per entry. Deletes the double clone and the quadratic
retain.

### 4. [bug][low][likely] The rendezvous relay spins on persistent receive errors — `crates/rendezvous/src/relay.rs:140,155`

`recv_from` errors `continue` with no backoff. On Windows an ICMP
port-unreachable from an earlier send surfaces as a receive error; this exact
pattern is documented and handled with a sleep twice elsewhere in the slice
(`crates/net/src/discovery.rs:95-99`, `crates/rendezvous/src/natsim.rs:188-191`).
A relay whose socket wedges burns a worker thread forever. Fix: the 10 ms sleep
the other two use. Deletes nothing.

### 5. [bug][low][confirmed] Add-On state save keys collide after sanitising — `crates/net/src/host_setup.rs:169-173`

`save_path` replaces `:` and `/` with `-` in the save key (`{mode}-{map}`), so
two distinct maps that sanitise to the same string (e.g. `a:b` and `a-b`) share
one `<key>.save.json`; a game on one map silently loads the other's Add-On state
(money, ranks, mini-game config). Fix: encode the key without loss (hex or a
base32 of the raw key in the filename), or keep both characters in a
filename-safe form. Deletes the collision, nothing else.

### 6. [bug][low][confirmed] A command from a replaced generation is dropped with no reply — `crates/net/src/server.rs:2326`

`Event::Command` guards on `peers.get(&owner).filter(|p| p.generation==generation)`
with no `else`: a command in flight when the player's connection is replaced by
a resume (`:2261`) never gets a `Message::Reply`. A client using the
`Client::command` helper (`client.rs:1196`) waits the full tick/stall budget for
an answer that was silently discarded. Fix: send
`Message::Reply { result: Err(Rejection::message("connection replaced")) }` on
the mismatch path (or drop it only when the peer is gone entirely). Deletes
nothing.

### 7. [perf][low][confirmed] Admin state is rewritten on the authority loop — `crates/net/src/server.rs:2329`

The `persist` closure handed to `recorder.command` runs
`AdminStore::persist` (`admin_store.rs:91`) — validate, serialize, atomic
replace — synchronously inside the tick loop. Bans and rank changes are rare,
but on a slow disk that is a whole-file write blocking the next ticks. Fix:
hand the state to a blocking task like `recovery.rs:112` does, keeping the
in-memory authority published immediately (the store already stages beside the
target). Deletes the blocking write from the loop.

### 8. [bug][low][confirmed] Lobby chat flooding is counted but still decoded — `crates/net/src/server.rs:1121-1128`

Past `LOBBY_REQUESTS_PER_SECOND` the loop `continue`s without forwarding, but
keeps `read_small_request` (up to 64 KB, MessagePack-decoded inline on the
runtime thread) for every datagram a lobby peer sends. Game peers get a token
bucket for movement (`:1258-1287`) and voice admission; the lobby read path has
no budget before decoding. 64 lobby slots × flooding costs decode CPU on the
executor. Fix: skip the read (or close) once the window is over budget, or
bound reads the way `MovementAllowance` does. Deletes nothing.

### 9. [bug][low][confirmed] `bri-replay` trusts the header length — `crates/net/src/replay.rs:215-223`

`open` reads a u32 from the file and allocates `vec![0; len]` (up to
`MAX_HEADER_BYTES` = 1 GiB) before reading, and its zstd decoder sets no
`window_log_max`, unlike every other decode in the crate (`codec.rs:56,178`).
A crafted or corrupted recording forces a gigabyte allocation and unbounded
window. It is a local tool reading a local file, so this is low, but the bound
the codec already establishes should apply here. Fix: cap the allocation to a
sane header size and set `window_log_max(27)`. Deletes nothing.

### 10. [design][low][question] Bulk request budget charges compressed bytes for 512 MB of expansion — `crates/net/src/codec.rs:33`, `crates/net/src/server.rs:1233-1237`

`BULK_REQUEST_BUDGET` (128 MB) is drawn by the declared (compressed) length,
while a bulk request may expand to `MAX_BULK_DECODED` (512 MB). Two concurrent
admin bulk uploads each reserve a small compressed cost yet can each allocate
and expand to half a gigabyte, so the budget does not bound the memory it is
meant to bound. Only administrators (authenticated host credentials) reach it,
so question rather than bug; if the budget means memory, charge the expanded
limit or cap concurrent bulk decodes. Deletes nothing.

### 11. [bug][low][confirmed] Rendezvous service panics on a poisoned lock — `crates/rendezvous/src/service.rs:230,280,305`

`state.lock().unwrap()` — every other lock in the slice uses
`unwrap_or_else(|e| e.into_inner())` (e.g. `admin_store.rs`, `server.rs:2384`).
A panic anywhere while the state mutex is held kills the service task; every
host loses its join code and every lookup fails. Fix: `into_inner` like the
rest of the codebase. Deletes nothing.

### 12. [perf][low][confirmed] The lobby reader decodes inline on the executor — `crates/net/src/client.rs:1452-1457`

`Arrival::open`'s reader decodes each frame with `codec::decode` directly on the
async task, while the game client's reader (`:859-873`) moves decoding to
`spawn_blocking` because frames are bounded only at 16 MB. Lobby frames are
small in practice, but a hostile or buggy server can send a large frame that
blocks an executor thread. Fix: the same spawn_blocking shape, or a smaller cap
for lobby messages. Deletes nothing.

## Retained exceptions

- **Join codes, relay and STUN exist while STATUS says "direct IP only"**
  (`codes.rs`, `rendezvous/`, `stun.rs`): kept, not re-reported — `DEFAULT_SERVICE`
  is `None` and STUN only runs when the player names a server; they are opt-in
  seams, off by default, matching the decision's letter.
- **The client re-validates everything the host sent** (`replica.rs:295-353`):
  kept — the peer's replica is fed by a hostile host on the join-code/relay
  paths and by a MITM on first-use pins; bounds are cheap per delta.
- **`MOVEMENT_REDUNDANCY` of 12 repeated inputs per datagram**
  (`protocol.rs:75`): kept — the session dedupes by sequence
  (`sim/src/session.rs:2480`), so loss costs nothing and the wire cost is bounded.
- **Server closes peers whose frame cannot be encoded** (`server.rs:712-718`):
  kept — a divergent replica is worse than a reconnect.
- **`PanicFuse` stopping a repeatedly-failing host** (`server.rs:2049-2088`):
  kept — a host that keeps panicking is broken; the final world is still saved.
- **Handshake Retry only above half capacity** (`server.rs:2206`): kept —
  spoofed addresses are bounded by the per-address cap without taxing ordinary
  joins.
- **`impair.rs`, `natsim.rs`, `testing/` shipped as pub modules**: kept —
  headless-evidence-only infrastructure, never on a gameplay path.
- **`allocator.rs` hardcoding mimalloc option 15**: kept — the unit test pins
  the numbering against a library renumber.

## Coverage

```
crates/admin/src/lib.rs	full
crates/identity/src/lib.rs	full
crates/net/build.rs	full
crates/net/src/addon_data.rs	full
crates/net/src/address_code.rs	full
crates/net/src/admin_store.rs	full
crates/net/src/allocator.rs	full
crates/net/src/backlog.rs	full
crates/net/src/bin/bot_scenario_probe.rs	full
crates/net/src/bin/bri-replay.rs	full
crates/net/src/bin/bri-server.rs	full
crates/net/src/bin/build_load_probe.rs	full
crates/net/src/bin/network_probe.rs	full
crates/net/src/client.rs	full
crates/net/src/codec.rs	full
crates/net/src/codes.rs	full
crates/net/src/content_identity.rs	full
crates/net/src/dedicated.rs	full
crates/net/src/discovery.rs	full
crates/net/src/host_setup.rs	full
crates/net/src/impair.rs	full
crates/net/src/invite.rs	full
crates/net/src/lag.rs	full
crates/net/src/lib.rs	full
crates/net/src/map_content.rs	full
crates/net/src/natpmp.rs	full
crates/net/src/packages.rs	full
crates/net/src/protocol.rs	full
crates/net/src/reach.rs	full
crates/net/src/recovery.rs	full
crates/net/src/replay.rs	full
crates/net/src/replica.rs	full
crates/net/src/server.rs	full
crates/net/src/stream.rs	full
crates/net/src/stun.rs	full
crates/net/src/testing/items.rs	full
crates/net/src/testing/mod.rs	full
crates/net/src/testing/vehicles.rs	full
crates/net/src/tick_clock.rs	full
crates/net/src/timer_resolution.rs	full
crates/net/src/traffic.rs	full
crates/net/src/upnp.rs	full
crates/net/src/voice.rs	full
crates/net/src/wire.rs	full
crates/rendezvous/src/bin/bri-rendezvous.rs	full
crates/rendezvous/src/lib.rs	full
crates/rendezvous/src/natsim.rs	full
crates/rendezvous/src/proto.rs	full
crates/rendezvous/src/relay.rs	full
crates/rendezvous/src/service.rs	full
```
