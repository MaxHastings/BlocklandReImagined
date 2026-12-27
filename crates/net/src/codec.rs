//! The one wire format. Every message is MessagePack with named struct
//! fields: binary (floats and integers at native width, about half of JSON's
//! size and much faster to encode) yet self-describing, so every serde
//! representation the shared types use, including adjacently tagged
//! commands, round-trips exactly. `protocol::VERSION` pins the schema.
//! Reliable frames are length-prefixed; server frames are also zstd
//! compressed. Unreliable datagrams are uncompressed and compact: fields by
//! position rather than by name, several state items packed into one
//! datagram (see `docs/audits/network-bandwidth.md`).
//! Every length is bounded before allocating, decoding rejects trailing
//! bytes, and server request admission accounts for body bytes through
//! command dispatch.
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::io::Read;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
pub const MAX_HELLO: usize = 64 * 1024;
/// Fits full native event lists and converted stock builds. Requests are not
/// compressed, so this is independent of the compressed server MAX_FRAME cap.
pub const MAX_REQUEST: usize = 64 * 1024 * 1024;
/// Largest command a player without the bulk capability (build loading, held
/// by administrators) may send. The worst native event list is ~2.4 MB.
pub const PLAYER_MAX_REQUEST: usize = 4 * 1024 * 1024;
/// Each peer's own queued/in-flight command body bytes. One peer's traffic
/// only ever waits on this allowance, never on another peer's.
pub const PEER_REQUEST_BUDGET: usize = PLAYER_MAX_REQUEST;
/// Every command reserves at least this much of its peer's allowance, which
/// bounds a peer to 8 commands in flight however small they are.
pub const MIN_REQUEST_COST: usize = PEER_REQUEST_BUDGET / 8;
/// Shared queued/in-flight bytes of bulk commands larger than
/// [`PLAYER_MAX_REQUEST`], which only administrators may send.
pub const BULK_REQUEST_BUDGET: usize = 128 * 1024 * 1024;
pub const MAX_FRAME: usize = 16 * 1024 * 1024;
/// A request frame's length word with this bit set holds a zstd frame.
pub const COMPRESSED: u32 = 1 << 31;
/// Requests larger than this are compressed (a build upload is text-heavy
/// and shrinks several times; small commands are not worth the work).
pub const COMPRESS_OVER: usize = 16 * 1024;
/// Largest expanded bulk request (an administrator's build upload): a
/// million packed bricks with their source records.
pub const MAX_BULK_DECODED: usize = 512 * 1024 * 1024;
pub const MAX_DECODED: usize = 128 * 1024 * 1024;
use crate::protocol::MAX_DATAGRAM;
/// Server frame: bounded MessagePack, then zstd.
pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>> {
    let raw = encode_request(message, MAX_DECODED).context("Outgoing state exceeds budget")?;
    let packed = zstd::bulk::compress(&raw, 1)?;
    ensure!(packed.len() <= MAX_FRAME, "Outgoing frame exceeds budget");
    Ok(packed)
}
pub fn decode<T: DeserializeOwned>(frame: &[u8]) -> Result<T> {
    from_bytes(&expand_server_frame(frame, MAX_DECODED)?)
}
/// Bound a server frame's decompression before allocating. Unknown-length
/// frames from an older host reserve the existing full decoded-frame limit.
pub(crate) fn server_frame_bound(frame: &[u8]) -> Result<usize> {
    expansion_bound(frame, MAX_DECODED)
}
pub(crate) fn expand_server_frame(frame: &[u8], bound: usize) -> Result<Vec<u8>> {
    expand_server_frame_with_window(frame, bound, 27)
}

/// The join challenge and loading conversation never carry a world.
/// Their own decoded bound is applied before reading any payload.
pub(crate) fn decode_control<T: DeserializeOwned>(frame: &[u8], limit: usize) -> Result<T> {
    let bound = expansion_bound(frame, limit)?;
    // Legacy streaming encoders may advertise their standard 2 MiB window
    // even for a small message. Keep that compatibility, not a 128 MiB window.
    from_bytes(&expand_server_frame_with_window(
        frame,
        bound,
        limit.next_power_of_two().ilog2().max(21),
    )?)
}

fn expand_server_frame_with_window(frame: &[u8], bound: usize, window_log: u32) -> Result<Vec<u8>> {
    ensure!(
        frame.len() <= MAX_FRAME && bound <= MAX_DECODED,
        "Oversized compressed frame"
    );
    let mut decoder = zstd::stream::read::Decoder::new(frame)?;
    decoder.window_log_max(window_log)?;
    let decoded = bri_files::read_bounded(&mut decoder, bound as u64)
        .context("Expanded frame exceeds budget")?;
    Ok(decoded)
}
/// One unreliable datagram in the compact form, bounded so it always fits a
/// QUIC datagram frame.
pub fn encode_datagram<T: Serialize>(message: &T) -> Result<Vec<u8>> {
    encode_with(message, MAX_DATAGRAM, false).context("Datagram exceeds budget")
}
/// Largest array header [`pack_datagrams`] writes before its items.
const ARRAY_HEADER: usize = 3;
/// Largest item [`pack_datagrams`] carries: an item and its batch's header
/// always fit one datagram.
pub const MAX_DATAGRAM_ITEM: usize = MAX_DATAGRAM - ARRAY_HEADER;
/// One item of a datagram batch in the compact form.
pub fn encode_datagram_item<T: Serialize>(item: &T) -> Result<Vec<u8>> {
    encode_with(item, MAX_DATAGRAM_ITEM, false).context("Datagram item exceeds budget")
}
/// Pack encoded items, in order, into as few datagrams as fit: each one a
/// MessagePack array of items, decoded with `decode_datagram::<Vec<T>>`.
/// One packet's header costs more than a pose, so this is most of the win.
pub fn pack_datagrams<'a>(items: impl IntoIterator<Item = &'a [u8]>) -> Vec<Vec<u8>> {
    fn finish(out: &mut Vec<Vec<u8>>, items: &mut Vec<&[u8]>) {
        if items.is_empty() {
            return;
        }
        let mut bytes = Vec::with_capacity(MAX_DATAGRAM);
        match items.len() {
            n @ 0..=15 => bytes.push(0x90 | n as u8),
            n => {
                bytes.push(0xdc);
                bytes.extend_from_slice(&(n as u16).to_be_bytes());
            }
        }
        for item in items.drain(..) {
            bytes.extend_from_slice(item);
        }
        out.push(bytes);
    }
    let mut out = Vec::new();
    let mut batch = Vec::new();
    let mut size = ARRAY_HEADER;
    for item in items {
        debug_assert!(item.len() <= MAX_DATAGRAM_ITEM);
        if size + item.len() > MAX_DATAGRAM {
            finish(&mut out, &mut batch);
            size = ARRAY_HEADER;
        }
        size += item.len();
        batch.push(item);
    }
    finish(&mut out, &mut batch);
    out
}
pub fn decode_datagram<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    ensure!(bytes.len() <= MAX_DATAGRAM, "Oversized datagram");
    from_bytes(bytes)
}
/// Strict decode: the whole buffer is exactly one message.
pub(crate) fn from_bytes<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let mut cursor = std::io::Cursor::new(bytes);
    let value = rmp_serde::from_read(&mut cursor).context("Malformed message")?;
    ensure!(
        cursor.position() == bytes.len() as u64,
        "Trailing bytes after message"
    );
    Ok(value)
}
pub async fn write_frame(stream: &mut quinn::SendStream, bytes: &[u8]) -> Result<()> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX_FRAME,
        "Invalid frame length"
    );
    stream
        .write_all(&(bytes.len() as u32).to_le_bytes())
        .await?;
    stream.write_all(bytes).await?;
    Ok(())
}
pub async fn read_frame(stream: &mut quinn::RecvStream, limit: usize) -> Result<Vec<u8>> {
    let length = read_length(stream, limit).await?;
    read_body(stream, length).await
}
async fn read_length(stream: &mut quinn::RecvStream, limit: usize) -> Result<usize> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_le_bytes(length) as usize;
    ensure!(length > 0 && length <= limit, "Invalid frame length");
    Ok(length)
}
async fn read_body(stream: &mut quinn::RecvStream, length: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; length];
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        stream.read_exact(&mut bytes),
    )
    .await??;
    Ok(bytes)
}
pub async fn read_small_request<T: DeserializeOwned>(stream: &mut quinn::RecvStream) -> Result<T> {
    from_bytes(&read_frame(stream, MAX_HELLO).await?)
}
/// A request frame's length and whether its body is compressed.
async fn read_request_length(stream: &mut quinn::RecvStream) -> Result<(usize, bool)> {
    let mut word = [0; 4];
    stream.read_exact(&mut word).await?;
    let word = u32::from_le_bytes(word);
    let length = (word & !COMPRESSED) as usize;
    ensure!(length > 0 && length <= MAX_REQUEST, "Invalid frame length");
    Ok((length, word & COMPRESSED != 0))
}
/// A request body as MessagePack, expanding a compressed one to at most
/// `expanded` bytes.
fn request_body(bytes: Vec<u8>, compressed: bool, expanded: usize) -> Result<Vec<u8>> {
    if !compressed {
        ensure!(bytes.len() <= expanded, "Request exceeds budget");
        return Ok(bytes);
    }
    let mut decoded = Vec::new();
    let mut decoder = zstd::stream::read::Decoder::new(bytes.as_slice())?;
    decoder.window_log_max(27)?;
    decoder
        .take(expanded as u64 + 1)
        .read_to_end(&mut decoded)?;
    ensure!(decoded.len() <= expanded, "Expanded request exceeds budget");
    Ok(decoded)
}
/// What a request frame may draw on: its budget, the permits it reserves
/// and how large its body may expand if compressed.
pub struct Admission {
    pub budget: Arc<Semaphore>,
    pub cost: u32,
    pub expanded: usize,
    /// Separate budget for compressed payload expansion. It is held through
    /// dispatch along with the wire-body reservation.
    pub expansion_budget: Arc<Semaphore>,
}
/// The wire and expanded-body reservations travel with the parsed command.
#[derive(Debug)]
pub struct RequestPermit {
    _wire: OwnedSemaphorePermit,
    _expanded: Option<OwnedSemaphorePermit>,
}

/// The normal encoder declares one zstd frame's exact content size. Unknown
/// sizes reserve the full permitted expansion; a declared size is also the
/// decoder's hard cap, so a malicious header cannot undercharge extra bytes.
fn expansion_bound(bytes: &[u8], limit: usize) -> Result<usize> {
    let declared = zstd::zstd_safe::get_frame_content_size(bytes)
        .map_err(|_| anyhow::anyhow!("Invalid compressed request"))?
        .unwrap_or(limit as u64);
    ensure!(
        declared > 0 && declared <= limit as u64,
        "Expanded request exceeds budget"
    );
    Ok(declared as usize)
}

/// Reserve before allocating/reading the wire body, and then reserve its
/// expansion before decoding. Distinct budgets avoid partial-reservation
/// deadlocks: compressed wire data never occupies the expansion budget.
pub async fn read_budgeted_request<T: DeserializeOwned + Send + 'static>(
    stream: &mut quinn::RecvStream,
    admit: impl FnOnce(usize) -> Result<Admission>,
) -> Result<(T, RequestPermit)> {
    let (length, compressed) = read_request_length(stream).await?;
    let Admission {
        budget,
        cost,
        expanded,
        expansion_budget,
    } = admit(length)?;
    let wire = budget.acquire_many_owned(cost).await?;
    let bytes = read_body(stream, length).await?;
    let (expanded, body) = if compressed {
        let bound = expansion_bound(&bytes, expanded)?;
        (
            bound,
            Some(expansion_budget.acquire_many_owned(bound as u32).await?),
        )
    } else {
        (expanded, None)
    };
    let permit = RequestPermit {
        _wire: wire,
        _expanded: body,
    };
    // A bulk request takes a while to expand and decode: off the runtime.
    // Keep the permits inside the blocking job even if its peer disconnects
    // while decoding; cancellation must not make that memory unaccounted.
    tokio::task::spawn_blocking(move || {
        let request = from_bytes(&request_body(bytes, compressed, expanded)?)?;
        Ok((request, permit))
    })
    .await?
}
/// Write a request no larger than `limit` on the wire. An administrator's
/// bulk request (a `limit` above [`PLAYER_MAX_REQUEST`]) may expand to
/// [`MAX_BULK_DECODED`]; anything over [`COMPRESS_OVER`] is compressed.
pub async fn write_request<T: Serialize>(
    stream: &mut quinn::SendStream,
    request: &T,
    limit: usize,
) -> Result<()> {
    ensure!(limit <= MAX_REQUEST, "Invalid request limit");
    let expanded = if limit > PLAYER_MAX_REQUEST {
        MAX_BULK_DECODED
    } else {
        limit
    };
    let (bytes, word) = frame_request(request, limit, expanded)?;
    stream.write_all(&word.to_le_bytes()).await?;
    stream.write_all(&bytes).await?;
    Ok(())
}
/// The body and length word of a request frame.
pub fn frame_request<T: Serialize>(
    request: &T,
    limit: usize,
    expanded: usize,
) -> Result<(Vec<u8>, u32)> {
    let bytes = encode_with(request, expanded, true)?;
    if bytes.len() <= COMPRESS_OVER {
        ensure!(bytes.len() <= limit, "Oversized request");
        let word = bytes.len() as u32;
        return Ok((bytes, word));
    }
    let packed = zstd::bulk::compress(&bytes, 1)?;
    if packed.len() < bytes.len() && packed.len() <= limit {
        let word = packed.len() as u32 | COMPRESSED;
        return Ok((packed, word));
    }
    // The framed protocol supports either representation. Incompressible
    // but otherwise valid payloads must not be refused just because zstd
    // added an envelope (or spend time decoding a larger body).
    ensure!(bytes.len() <= limit, "Oversized request");
    let word = bytes.len() as u32;
    Ok((bytes, word))
}
pub async fn write_small_request<T: Serialize>(
    stream: &mut quinn::SendStream,
    request: &T,
) -> Result<()> {
    write_frame(stream, &encode_request(request, MAX_HELLO)?).await
}
/// Bound the serialization buffer as it grows, before any stream bytes are
/// written. A rejected local request leaves the framed stream synchronized.
pub fn encode_request<T: Serialize>(request: &T, limit: usize) -> Result<Vec<u8>> {
    encode_with(request, limit, true)
}
/// Named (self-describing maps) or compact (positional arrays) MessagePack,
/// bounded as it grows.
fn encode_with<T: Serialize>(request: &T, limit: usize, named: bool) -> Result<Vec<u8>> {
    ensure!(limit <= MAX_BULK_DECODED, "Invalid serialization limit");
    struct Bounded {
        bytes: Vec<u8>,
        limit: usize,
        overflowed: bool,
    }
    impl std::io::Write for Bounded {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
                self.overflowed = true;
                return Err(std::io::Error::other("Oversized request"));
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = Bounded {
        bytes: Vec::new(),
        limit,
        overflowed: false,
    };
    let result = if named {
        rmp_serde::encode::write_named(&mut writer, request)
    } else {
        rmp_serde::encode::write(&mut writer, request)
    };
    ensure!(!writer.overflowed, "Oversized request");
    result.context("Could not encode message")?;
    Ok(writer.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The checkpoint's archetype table carries a controller's module as
    /// MessagePack binary (a byte each, not a number each), and the client
    /// compiles what arrives.
    #[test]
    fn archetype_controllers_travel_as_bytes_and_compile() {
        let module = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/samples/sample-wall-kick/controller/wall_kick.wasm"),
        )
        .unwrap();
        let mut table = bri_sim::archetype::Archetypes::default();
        let mut kicker = table.resolve(bri_sim::archetype::ArchetypeId(0)).clone();
        kicker.id = "sample-wall-kick:archetype/kicker".into();
        let mut without = table.clone();
        without.add(kicker.clone()).unwrap();
        kicker.controller = Some(bri_sim::archetype::ControllerSource {
            id: "sample-wall-kick:controller/wall-kick".into(),
            module: module.clone(),
        });
        let id = table.add(kicker).unwrap();
        let plain = encode_request(&without, MAX_DECODED).unwrap().len();
        let bytes = encode_request(&table, MAX_DECODED).unwrap();
        assert!(
            bytes.len() - plain < module.len() + 96,
            "{} more bytes for a {}-byte module",
            bytes.len() - plain,
            module.len()
        );
        let mut back: bri_sim::archetype::Archetypes = from_bytes(&bytes).unwrap();
        back.validate().unwrap();
        assert_eq!(back.resolve(id).controller, table.resolve(id).controller);
        assert!(bri_sim::archetype::bind_controllers(&mut back).is_empty());
        assert!(back.resolve(id).movement.controller.is_some());
        assert!(
            back.resolve(bri_sim::archetype::ArchetypeId(0))
                .movement
                .controller
                .is_none()
        );
    }
    #[test]
    fn maximum_native_event_strings_fit_even_with_json_escaping() {
        let event = bri_world::EventRow {
            conditions: vec![],
            preserved: None,
            enabled: false,
            input: "\u{1}".repeat(128),
            delay_ms: 300_000,
            target: bri_world::EventTarget::Named("\u{1}".repeat(128)),
            output: "\u{1}".repeat(128),
            params: vec![bri_world::EventValue::Datablock(Some("\u{1}".repeat(256))); 4],
        };
        let preserved = bri_world::EventRow {
            conditions: vec![],
            preserved: Some(bri_events::PreservedRow {
                original: "\u{1}".repeat(2048),
                diagnostic: "\u{1}".repeat(1024),
            }),
            enabled: false,
            input: String::new(),
            delay_ms: 0,
            target: bri_world::EventTarget::Slot(bri_events::Slot::SelfBrick),
            output: String::new(),
            params: vec![],
        };
        let mut rows = vec![event; bri_world::MAX_EVENTS_PER_BRICK / 2];
        rows.resize(bri_world::MAX_EVENTS_PER_BRICK, preserved);
        let request = crate::protocol::Request {
            sequence: u64::MAX,
            aim: Some(bri_sim::session::ActionAim {
                yaw: std::f32::consts::PI,
                pitch: -std::f32::consts::FRAC_PI_2,
            }),
            command: bri_sim::session::Command::Tool(bri_sim::session::ToolAction::SetEvents {
                brick: u64::MAX,
                events: rows,
            }),
            upload: None,
        };
        let bytes = encode_request(&request, MAX_REQUEST).unwrap();
        assert!(bytes.len() <= PLAYER_MAX_REQUEST && bytes.len() <= MAX_FRAME);
        eprintln!("Worst native event request: {} bytes", bytes.len());
        let decoded: crate::protocol::Request = from_bytes(&bytes).unwrap();
        let bri_sim::session::Command::Tool(bri_sim::session::ToolAction::SetEvents {
            events, ..
        }) = decoded.command
        else {
            panic!()
        };
        assert_eq!(events.len(), bri_world::MAX_EVENTS_PER_BRICK);
    }
    #[test]
    fn large_requests_are_compressed_and_expand_only_within_their_budget() {
        let text = "+-OWNER 12345 ".repeat(20_000);
        let (bytes, word) = frame_request(&text, MAX_REQUEST, MAX_BULK_DECODED).unwrap();
        assert!(word & COMPRESSED != 0 && bytes.len() * 10 < text.len());
        let decoded = request_body(bytes.clone(), true, MAX_BULK_DECODED).unwrap();
        assert_eq!(from_bytes::<String>(&decoded).unwrap(), text);
        assert!(
            request_body(bytes, true, text.len() / 2).is_err(),
            "Expansion is bounded"
        );
        let (small, word) = frame_request(&"hi", MAX_REQUEST, MAX_BULK_DECODED).unwrap();
        assert_eq!(word as usize, small.len());
    }
    #[test]
    fn incompressible_requests_fit_the_same_wire_limit_as_their_raw_body() {
        let mut rng = 0xabc123u64;
        let raw: Vec<u8> = (0..64 * 1024)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                rng as u8
            })
            .collect();
        let payload = serde_bytes::ByteBuf::from(raw);
        let encoded = encode_request(&payload, MAX_REQUEST).unwrap();
        assert!(zstd::bulk::compress(&encoded, 1).unwrap().len() >= encoded.len());
        let (body, word) = frame_request(&payload, encoded.len(), encoded.len()).unwrap();
        assert_eq!(word as usize, encoded.len());
        assert_eq!(body, encoded);
        assert_eq!(from_bytes::<serde_bytes::ByteBuf>(&body).unwrap(), payload);
        assert!(request_body(body, false, encoded.len() - 1).is_err());
    }

    #[test]
    fn compressed_request_reservations_follow_the_expanded_body_not_the_wire_size() {
        let text = "x".repeat(2 * 1024 * 1024);
        let encoded = encode_request(&text, PLAYER_MAX_REQUEST).unwrap();
        let (packed, word) = frame_request(&text, PLAYER_MAX_REQUEST, PLAYER_MAX_REQUEST).unwrap();
        assert_ne!(word & COMPRESSED, 0);
        assert!(packed.len() < MIN_REQUEST_COST);
        assert_eq!(
            expansion_bound(&packed, PLAYER_MAX_REQUEST).unwrap(),
            encoded.len()
        );
        assert!(expansion_bound(&packed, MIN_REQUEST_COST).is_err());
        let mut concatenated = packed.clone();
        concatenated.extend_from_slice(&zstd::bulk::compress(b"extra", 1).unwrap());
        let bound = expansion_bound(&concatenated, PLAYER_MAX_REQUEST).unwrap();
        assert!(
            request_body(concatenated, true, bound).is_err(),
            "additional frames cannot expand beyond the reserved body"
        );
    }

    #[test]
    fn tagged_commands_round_trip_and_trailing_bytes_are_rejected() {
        use bri_sim::session::Command;
        for command in [
            Command::Activate,
            Command::Chat("hi".into()),
            Command::SwitchSeat(-1),
            Command::Suicide,
        ] {
            let request = crate::protocol::Request::new(7, command, None);
            let mut bytes = encode_request(&request, MAX_HELLO).unwrap();
            let decoded: crate::protocol::Request = from_bytes(&bytes).unwrap();
            assert_eq!(format!("{decoded:?}"), format!("{request:?}"));
            bytes.push(0);
            assert!(from_bytes::<crate::protocol::Request>(&bytes).is_err());
        }
    }
    #[test]
    fn worst_case_datagrams_fit_the_datagram_budget() {
        use crate::protocol::*;
        let input = bri_sim::player::MoveInput {
            attack: true,
            forward: -1.0,
            right: 1.0,
            yaw: -std::f32::consts::PI,
            pitch: std::f32::consts::FRAC_PI_2,
            head_yaw: 1.0,
            action_look: Some(bri_sim::session::ActionAim {
                yaw: std::f32::consts::PI,
                pitch: -std::f32::consts::FRAC_PI_2,
            }),
            jump: true,
            crouch: true,
            jet: true,
            seen: u64::MAX,
        };
        let movement = Movement {
            version: VERSION,
            newest: u64::MAX,
            inputs: vec![input; MOVEMENT_REDUNDANCY],
            camera: Some(bri_sim::session::CameraView {
                eye: [-999_999.9; 3],
                yaw: -std::f32::consts::PI,
                pitch: -std::f32::consts::FRAC_PI_2,
            }),
            seat: Some(bri_sim::session::SeatSince {
                vehicle: u64::MAX,
                seat: u8::MAX,
                since: u64::MAX,
            }),
        };
        let bytes = encode_datagram(&movement).unwrap();
        let pose = Datagram::Pose(Pose {
            passage_frame: Default::default(),
            passage_vehicle: None,
            tick: u64::MAX,
            acknowledged_input: u64::MAX,
            spawn_tick: u64::MAX,
            player: bri_sim::player::PlayerState {
                owner: u64::MAX,
                feet: [f32::MAX; 3],
                velocity: [f32::MAX; 3],
                yaw: 1.0,
                pitch: 1.0,
                head_yaw: 1.0,
                grounded: true,
                crouched: true,
                jetting: true,
                jump: Default::default(),
                archetype: bri_sim::archetype::ArchetypeId(u16::MAX),
                scale: f32::MAX,
                energy: f32::MAX,
                speed_scale: f32::MAX,
                walking: true,
                jump_locked: false,
                tick: bri_sim::player::TorqueTick {
                    feet: [f32::MAX; 3],
                    from: [f32::MAX; 3],
                    phase: u8::MAX,
                    jump: true,
                },
                tether: Some(bri_sim::player::Tether {
                    anchor: [f32::MAX; 3],
                    length: f32::MAX,
                    target: f32::MAX,
                    reel: f32::MAX,
                    swing: f32::MAX,
                    drift: [f32::MAX; 3],
                    keys: Some([f32::MAX; 2]),
                    winding: i8::MAX,
                    straight: true,
                }),
                controller: Some(bri_sim::archetype::ControllerState {
                    memory: [u8::MAX; 16],
                    intent: u8::MAX,
                    heading: Some(i16::MIN),
                }),
                pass_group: u8::MAX,
                posture: Default::default(),
            },
        });
        let vehicle = Datagram::Vehicle(bri_sim::session::VehiclePose {
            passage_frame: Default::default(),
            id: u64::MAX,
            tick: u64::MAX,
            position: [1.0; 3],
            rotation: [1.0; 4],
            velocity: [1.0; 3],
            steering: 1.0,
            wheel_suspension: vec![1.0; 16],
            wheel_rotation: vec![1.0; 16],
            wheel_contact: vec![true; 16],
            wheel_tire: vec![Default::default(); 16],
            turret_aim: [1.0; 2],
            jetting: true,
            driver_jump_held: true,
            driver_reversing: false,
            driver_braking: false,
            angular_velocity: [0.0; 3],
            mouse_steering: [0.0; 2],
            driver_input: 0,
            driver_steering: (false, false),
            steering_quiet: 0,
            actor: None,
            // Worst case on the wire: the health stays an exact f32, and
            // the wheels and sections ride at 1.0, the byte 255 that
            // reads back exact — 0.5 would quantize to 128/255 and break
            // the round trip.
            damage: Some(bri_vehicles::Damage {
                health: 0.5,
                wheel_damage: vec![1.0; 16],
                sections: vec![1.0; 3],
            }),
        });
        eprintln!(
            "Datagrams: movement {} bytes, pose {} bytes, vehicle {} bytes",
            bytes.len(),
            encode_datagram(&pose).unwrap().len(),
            encode_datagram(&vehicle).unwrap().len()
        );
        let orb = Datagram::Orb(Orb {
            tick: u64::MAX,
            owner: u64::MAX,
            eye: [f32::MAX; 3],
        });
        let items = [pose, vehicle, orb];
        let encoded: Vec<_> = items
            .iter()
            .map(|d| encode_datagram_item(d).unwrap())
            .collect();
        let packed = pack_datagrams(encoded.iter().map(Vec::as_slice));
        assert_eq!(packed.len(), 1);
        assert_eq!(decode_datagram::<Vec<Datagram>>(&packed[0]).unwrap(), items);
        // Many items split into full datagrams, in order.
        let many: Vec<_> = (0..40)
            .flat_map(|_| encoded.iter().map(Vec::as_slice))
            .collect();
        let packed = pack_datagrams(many.iter().copied());
        assert!(packed.len() > 1 && packed.iter().all(|d| d.len() <= MAX_DATAGRAM));
        let decoded: Vec<Datagram> = packed
            .iter()
            .flat_map(|d| decode_datagram::<Vec<Datagram>>(d).unwrap())
            .collect();
        assert_eq!(decoded.len(), 120);
        assert_eq!(decoded[..3], items);
        let decoded: Movement = decode_datagram(&bytes).unwrap();
        decoded.validate().unwrap();
        assert_eq!(decoded.sequenced().last().unwrap().0, u64::MAX);
        let hostile = Movement {
            newest: u64::MAX,
            ..decoded
        };
        assert_eq!(hostile.sequenced().count(), MOVEMENT_REDUNDANCY);
    }
    #[test]
    fn serialization_limit_is_exact_and_applies_to_hello_separately() {
        // Includes the length prefix; reject before appending overflow.
        assert_eq!(encode_request(&"abcd", 5).unwrap(), b"\xa4abcd");
        assert!(encode_request(&"abcd", 4).is_err());
        let large = "a".repeat(MAX_HELLO);
        assert!(encode_request(&large, MAX_HELLO).is_err());
        assert!(encode_request(&large, MAX_REQUEST).is_ok());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn quic_request_budget_is_reserved_before_body_and_released_by_dispatch_owner()
    -> Result<()> {
        let cert = rcgen::generate_simple_self_signed(vec!["blockland.local".into()])?;
        let certificate = cert.cert.der().clone();
        let key =
            quinn::rustls::pki_types::PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
        let config = quinn::ServerConfig::with_single_cert(vec![certificate.clone()], key.into())?;
        let server = quinn::Endpoint::server(config, "127.0.0.1:0".parse()?)?;
        let mut roots = quinn::rustls::RootCertStore::empty();
        roots.add(certificate)?;
        let mut client = quinn::Endpoint::client("127.0.0.1:0".parse()?)?;
        client.set_default_client_config(quinn::ClientConfig::with_root_certificates(Arc::new(
            roots,
        ))?);
        let connecting = client.connect(server.local_addr()?, "blockland.local")?;
        let incoming = server.accept().await.unwrap();
        let (client_connection, server_connection) =
            tokio::try_join!(connecting, incoming.into_future())?;
        let (mut send, _reply) = client_connection.open_bi().await?;
        write_frame(&mut send, &encode_request(&"abc", 4)?).await?; // 4 bytes.
        let (_reply, mut receive) = server_connection.accept_bi().await?;
        let budget = Arc::new(Semaphore::new(0));
        let task_budget = budget.clone();
        let task = tokio::spawn(async move {
            let result = read_budgeted_request::<String>(&mut receive, |length| {
                Ok(Admission {
                    budget: task_budget,
                    cost: length as u32,
                    expanded: length,
                    expansion_budget: Arc::new(Semaphore::new(length)),
                })
            })
            .await;
            (receive, result)
        });
        // Body has arrived but cannot be allocated/parsed before admission.
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        assert!(!task.is_finished());
        budget.add_permits(4);
        let (mut receive, result) =
            tokio::time::timeout(std::time::Duration::from_secs(2), task).await??;
        let (value, permit) = result?;
        assert_eq!(value, "abc");
        assert_eq!(budget.available_permits(), 0);
        drop(permit); // The server Event::Command owns this until dispatch.
        assert_eq!(budget.available_permits(), 4);
        // A small compressed wire body cannot slip a large expanded body
        // past the separate decoder/dispatch budget.
        let text = "x".repeat(100_000);
        let length = encode_request(&text, PLAYER_MAX_REQUEST)?.len();
        let (packed, word) = frame_request(&text, PLAYER_MAX_REQUEST, PLAYER_MAX_REQUEST)?;
        let wire = Arc::new(Semaphore::new(packed.len()));
        let expansion = Arc::new(Semaphore::new(0));
        send.write_all(&word.to_le_bytes()).await?;
        send.write_all(&packed).await?;
        let task_wire = wire.clone();
        let task_expansion = expansion.clone();
        let task = tokio::spawn(async move {
            let result = read_budgeted_request::<String>(&mut receive, |n| {
                Ok(Admission {
                    budget: task_wire,
                    cost: n as u32,
                    expanded: PLAYER_MAX_REQUEST,
                    expansion_budget: task_expansion,
                })
            })
            .await;
            (receive, result)
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while wire.available_permits() != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert!(!task.is_finished());
        assert_eq!(wire.available_permits(), 0);
        expansion.add_permits(length);
        let (mut receive, result) =
            tokio::time::timeout(std::time::Duration::from_secs(2), task).await??;
        let (decoded, permit) = result?;
        assert_eq!(decoded, text);
        assert_eq!(expansion.available_permits(), 0);
        drop(permit);
        assert_eq!(expansion.available_permits(), length);
        assert_eq!(wire.available_permits(), packed.len());
        // Only the oversized prefix is sent. Failure must be immediate without
        // waiting for its body or acquiring any of the now-zero body budget.
        let held = budget.clone().acquire_many_owned(4).await?;
        send.write_all(&((MAX_REQUEST + 1) as u32).to_le_bytes())
            .await?;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            read_budgeted_request::<String>(&mut receive, |length| {
                Ok(Admission {
                    budget: budget.clone(),
                    cost: length as u32,
                    expanded: length,
                    expansion_budget: Arc::new(Semaphore::new(length)),
                })
            }),
        )
        .await?;
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid frame length")
        );
        assert_eq!(budget.available_permits(), 0);
        drop(held);
        client.close(0_u32.into(), b"test complete");
        server.close(0_u32.into(), b"test complete");
        Ok(())
    }
}
