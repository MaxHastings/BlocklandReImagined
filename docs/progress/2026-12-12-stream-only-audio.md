# Speedkart race tracks stream instead of shipping at join

A guest joining a Speedkart server downloaded the gamemode's whole content
component (~54 MB) before the join finished, and 43 MB of that was the 21
race-track music files. The tracks only ever play for a player the rules
ask to hear one; everyone else downloaded them for nothing. A sound
datablock can now say `stream_only` beside its `music`: the file is no part
of the package's identity or download listing, and a player who plays the
track fetches it from the host just before playing.

Only flagged datablocks stream. Fanfares, gags, horns, music bricks and the
audio pack's fifteen songs are exactly as they were. The server music add-on
and `support_servermusic.rhai` keep working unchanged: track ids are the
same, and the host's fade and volume settings still apply, because the
fetched bytes go through the same decode path a shipped file does.

## The structural convention

A directory segment named `stream` (any case) is excluded from package
identity (`hash_dir`) and from the join listing (`Listing::of`) on both
sides, so a guest's installed directory — which never holds the streamed
files — re-hashes to the package's advertised identity, and the seal
fallback's re-hash check keeps passing. The host serves the files on demand:

- `bri_package::sync::stream_files(dir)` walks only under `stream`
  directories; code and over-budget files are refused and named as
  problems, never served.
- `PackageShelf` builds the streamed list per offered package (keyed by
  package id) and adds the files to its object map, so the existing chunked
  `Object` requests serve them with size and hash verification.
- `DownloadRequest::StreamManifest { id }` answers with the package's
  streamed `FileEntry` list; an id the server does not offer is refused.
- `fetch_stream_file(address, pin, package, path)` connects like any
  download, asks the manifest, fetches the file in `MAX_OBJECT_CHUNK`
  pieces and verifies size and SHA-256. The bytes never enter the cache: a
  streamed file is no part of any package's identity.

The client maps a sound's merged `package` folder (`<dir>/assets`, as
`kind_providers` names it) to the package id the joined package list uses,
because the manifest is asked by id and the ids are the same on both sides.
A track whose package no list names is not fetched; it fails like any
missing sound.

## Client playback

`PreparedSounds` records, per lower-case profile, a `StreamSpec` (package
folder, file, authored volume) for a `music` + `stream_only` datablock whose
file is not on disk. A track whose file is here — the host, or a client
that kept it — loads as always. `ClientAudio::stream_spec` answers a rule's
request; the App's fetch manager (`music_play` / `fetch_music` /
`drain_stream_music`) spawns `fetch_stream_file` on the tokio runtime,
decodes the bytes with `SoundAsset::music` (the checks `music_file` makes,
now shared), installs the result as a pack sound and re-runs the rule's
`MusicPlay` — same fade, same volume, same looping. A newer request
supersedes the fetch in flight; leaving the session aborts it, so a track
never arrives into the next session. The fetch is bounded at 60 seconds
whole, not per piece.

Speedkart's 21 tracks moved to
`gamemode_speedkart/content/assets/stream/music/`, their defs point there
and say `"stream_only": true`. The distribution zip still carries the files
(the install limit and walker are unchanged), so a host that installs the
pack holds them and can serve them; a guest's join listing leaves them out.
The join download for the gamemode's content component drops from ~54 MB
to ~11 MB.

## Evidence

- `cargo test -p bri-net --test package_sync`: 18 passed, including the new
  E7b — a join skips the streamed file, the manifest and bytes are served on
  request, and an unknown package id is refused.
- `cargo test -p bri-package`: 72 passed, including the `stream_files`
  walker tests (only `stream` directories, code refused, budget capped).
- `cargo test -p bri-weapons --lib`: passed, including the new
  `stream_only` serde test (absent defaults false, set reads, unset stays
  out of what an Add-On writes back, a misspelling is refused).
- `cargo test -p bri-client --lib`: passed, including the new
  `stream_only_music_waits_for_the_host_until_it_arrives` — a held file
  loads as any music, a missing one records its fetch spec, and an arrived
  track is held like any pack sound.
- `bri-addon-check content/speedkart-pack/gamemode_speedkart`: the content
  component checks clean (its rules companion's missing sibling Add-Ons are
  the pre-existing environment limitation of this checkout, unchanged).
  All 55 sound defs resolve; the 21 streamed ones are all `music` and all
  under `stream/`.
- `cargo fmt` clean; `cargo check -p bri-client`, `-p bri-audio`, `-p bri-net`
  clean.

## What is next

- An end-to-end playtest: host Speedkart, join as a guest, confirm the join
  download skips the tracks and the first race prepare fetches and plays one
  (sub-second for a ~2 MB track).
- Whether a streamed track the rules re-request while its fetch is in flight
  should wait on the fetch instead of restarting it (today it restarts; the
  rules change track at round boundaries, so this is rare).
