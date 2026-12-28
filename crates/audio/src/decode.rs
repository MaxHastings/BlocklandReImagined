//! Clip decoding (WAV PCM and Ogg Vorbis) through Symphonia.
//!
//! Decoding happens on the loading thread for preloaded clips. Streaming clips
//! keep their original compressed bytes in memory and decode incrementally on
//! the mixer thread (see [`StreamDecoder`]).

use std::io::Cursor;
use std::sync::Arc;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

/// Fully decoded interleaved PCM.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmClip {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved samples in -1..=1.
    pub samples: Box<[f32]>,
}

impl PcmClip {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    pub fn resident_bytes(&self) -> u64 {
        (self.samples.len() * std::mem::size_of::<f32>()) as u64
    }

    pub fn duration_seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.sample_rate.max(1))
    }
}

/// Format facts reported while decoding.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DecodeReport {
    pub bits_per_sample: Option<u16>,
    pub container_frames: Option<u64>,
    pub packets: u64,
    /// Packets rejected by the codec (skipped). Stock clips should have zero.
    pub corrupt_packets: u64,
    /// Samples that were NaN/inf (replaced with 0). Stock clips should have zero.
    pub non_finite_samples: u64,
}

/// Resource limits for a complete decode. `None` means that policy dimension is
/// not bounded by the caller; the initial allocation is still never taken from
/// an untrusted declared frame count when no byte budget is supplied.
#[derive(Clone, Copy, Debug, Default)]
pub struct DecodeBudget {
    pub max_decoded_bytes: Option<usize>,
    pub max_duration_seconds: Option<f64>,
}

impl DecodeBudget {
    pub const fn unbounded() -> Self {
        Self {
            max_decoded_bytes: None,
            max_duration_seconds: None,
        }
    }

    pub const fn bytes(max_decoded_bytes: usize) -> Self {
        Self {
            max_decoded_bytes: Some(max_decoded_bytes),
            max_duration_seconds: None,
        }
    }

    pub const fn duration(max_duration_seconds: f64) -> Self {
        Self {
            max_decoded_bytes: None,
            max_duration_seconds: Some(max_duration_seconds),
        }
    }

    pub const fn bytes_and_duration(max_decoded_bytes: usize, max_duration_seconds: f64) -> Self {
        Self {
            max_decoded_bytes: Some(max_decoded_bytes),
            max_duration_seconds: Some(max_duration_seconds),
        }
    }
}

#[derive(Debug)]
pub(crate) enum DecodeError {
    Message(String),
    Budget { needed: u64, budget: u64 },
}

impl DecodeError {
    fn into_message(self) -> String {
        match self {
            Self::Message(message) => message,
            Self::Budget { budget, .. } => {
                format!("decoded audio exceeds {budget} byte budget")
            }
        }
    }
}

impl From<String> for DecodeError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for DecodeError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_string())
    }
}

pub(crate) struct Opened {
    format: Box<dyn FormatReader + 'static>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    frames: Option<u64>,
    bits: Option<u16>,
}

fn open_reader(bytes: Arc<[u8]>, extension: Option<&str>) -> Result<Opened, String> {
    let bytes = pcm_wave_header(&bytes).map_or(bytes, Arc::from);
    open_media(Box::new(Cursor::new(bytes)), extension)
}

/// Probe and open any [`symphonia::core::io::MediaSource`]: the bytes of a
/// whole clip, or the arriving bytes of a streamed track as they land (see
/// [`crate::live`]).
pub(crate) fn open_media(
    source: Box<dyn MediaSource + 'static>,
    extension: Option<&str>,
) -> Result<Opened, String> {
    let mss = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("unrecognised container: {e}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "no audio track".to_string())?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "track has no audio codec parameters".to_string())?
        .clone();
    let track_id = track.id;
    let frames = track.num_frames;
    let bits = params
        .bits_per_coded_sample
        .or(params.bits_per_sample)
        .map(|b| b as u16);
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| format!("unsupported codec: {e}"))?;
    Ok(Opened {
        format,
        decoder,
        track_id,
        frames,
        bits,
    })
}

/// Some PCM exporters write WAVEFORMATEX's zero extension (and optional
/// zero padding) in `fmt `, which the demuxer accepts only in its 16-byte
/// form. Normalize that header in memory, preserving every sample and other
/// chunk. Non-PCM codecs and meaningful extensions belong to the decoder.
fn pcm_wave_header(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut at = 12usize;
    let mut found = None;
    while at < bytes.len() {
        let header = bytes.get(at..at.checked_add(8)?)?;
        let size = u32::from_le_bytes(header[4..8].try_into().ok()?) as usize;
        let start = at + 8;
        let end = start.checked_add(size)?;
        let data = bytes.get(start..end)?;
        if &header[..4] == b"fmt " {
            if found.is_some()
                || !(18..=64).contains(&size)
                || size & 1 != 0
                || data[..2] != [1, 0]
                || data[16..].iter().any(|v| *v != 0)
            {
                return None;
            }
            found = Some((at, end, size - 16));
        }
        at = end.checked_add(size & 1)?;
    }
    if at != bytes.len() {
        return None;
    }
    let (start, end, removed) = found?;
    let declared = (u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize).checked_add(8)?;
    // A legacy exporter may have counted the minimal PCM header in RIFF's
    // length while writing the extended one. Accept only that exact deficit.
    if declared != bytes.len() && declared.checked_add(removed)? != bytes.len() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() - removed);
    out.extend_from_slice(&bytes[..start + 4]);
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&bytes[start + 8..start + 24]);
    out.extend_from_slice(&bytes[end..]);
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

/// Decode an entire clip to interleaved f32 PCM under `budget`.
pub fn decode_all(
    bytes: &[u8],
    extension: Option<&str>,
    budget: DecodeBudget,
) -> Result<(PcmClip, DecodeReport), String> {
    decode_all_typed(bytes, extension, budget).map_err(DecodeError::into_message)
}

pub(crate) fn decode_all_typed(
    bytes: &[u8],
    extension: Option<&str>,
    budget: DecodeBudget,
) -> Result<(PcmClip, DecodeReport), DecodeError> {
    let data: Arc<[u8]> = Arc::from(bytes);
    let Opened {
        mut format,
        mut decoder,
        track_id,
        frames,
        bits,
    } = open_reader(data, extension)?;
    let mut report = DecodeReport {
        bits_per_sample: bits,
        container_frames: frames,
        ..Default::default()
    };
    // A declared frame count is untrusted host data. Never use it for an
    // unbounded allocation; a byte budget also caps the initial hint.
    let hint = match budget.max_decoded_bytes {
        Some(max) => (frames.unwrap_or(0).min(max as u64 / 4)) as usize,
        None => 0,
    };
    let mut samples: Vec<f32> = Vec::with_capacity(hint);
    let mut spec: Option<(u32, u16)> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("container read failed: {e}").into()),
        };
        if packet.track_id != track_id {
            continue;
        }
        report.packets += 1;
        match decoder.decode(&packet) {
            Ok(buf) => {
                let s = buf.spec();
                let this = (s.rate(), s.channels().count() as u16);
                match spec {
                    None => spec = Some(this),
                    Some(prev) if prev != this => {
                        return Err(
                            format!("format changed mid-stream {prev:?} -> {this:?}").into()
                        );
                    }
                    _ => {}
                }
                let additional = buf.samples_interleaved();
                let next = samples
                    .len()
                    .checked_add(additional)
                    .ok_or_else(|| "decoded sample count overflow".to_string())?;
                if let Some(max) = budget.max_decoded_bytes
                    && next > max / 4
                {
                    return Err(DecodeError::Budget {
                        needed: u64::try_from(next.saturating_mul(4)).unwrap_or(u64::MAX),
                        budget: u64::try_from(max).unwrap_or(u64::MAX),
                    });
                }
                if let Some(seconds) = budget.max_duration_seconds {
                    let rate = s.rate() as f64;
                    let channels = s.channels().count() as f64;
                    if rate <= 0.0 || channels <= 0.0 {
                        return Err("empty audio format".into());
                    }
                    if next as f64 / (rate * channels) > seconds {
                        return Err(format!("decoded audio exceeds {seconds} second budget").into());
                    }
                }
                // Grow the output only after the complete packet fits the
                // budget. There is no second scratch allocation to bypass it.
                let start = samples.len();
                samples.resize(next, 0.0);
                buf.copy_to_slice_interleaved(&mut samples[start..]);
                for v in &mut samples[start..] {
                    if !v.is_finite() {
                        *v = 0.0;
                        report.non_finite_samples += 1;
                    }
                }
            }
            Err(SymError::DecodeError(_)) => report.corrupt_packets += 1,
            Err(e) => return Err(format!("decode failed: {e}").into()),
        }
    }
    let (sample_rate, channels) = spec.ok_or_else(|| "no decodable audio".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("empty audio format".into());
    }
    Ok((
        PcmClip {
            sample_rate,
            channels,
            samples: samples.into_boxed_slice(),
        },
        report,
    ))
}

/// Incremental decoder for streamed clips. Owns the compressed bytes (shared),
/// so restarting a loop never touches the filesystem.
pub struct StreamDecoder {
    bytes: Arc<[u8]>,
    extension: Option<&'static str>,
    format: Box<dyn FormatReader + 'static>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    pub sample_rate: u32,
    pub channels: u16,
    scratch: Vec<f32>,
    finished: bool,
}

impl std::fmt::Debug for StreamDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamDecoder")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("finished", &self.finished)
            .finish()
    }
}

impl StreamDecoder {
    pub fn open(
        bytes: Arc<[u8]>,
        extension: Option<&'static str>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, String> {
        let Opened {
            format,
            decoder,
            track_id,
            ..
        } = open_reader(bytes.clone(), extension)?;
        Ok(Self {
            bytes,
            extension,
            format,
            decoder,
            track_id,
            sample_rate,
            channels,
            scratch: Vec::new(),
            finished: false,
        })
    }

    /// Append the next decoded packet's interleaved frames to `out`.
    /// Returns `Ok(false)` at end of stream.
    pub fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if self.finished {
            return Ok(false);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => {
                    self.finished = true;
                    return Ok(false);
                }
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    self.finished = true;
                    return Ok(false);
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count() as u16;
                    if ch != self.channels || buf.spec().rate() != self.sample_rate {
                        return Err("stream format differs from manifest".into());
                    }
                    self.scratch.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut self.scratch);
                    out.extend(
                        self.scratch
                            .iter()
                            .map(|v| if v.is_finite() { *v } else { 0.0 }),
                    );
                    return Ok(true);
                }
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Rewind to the start (used for looping streams).
    pub fn restart(&mut self) -> Result<(), String> {
        let Opened {
            format,
            decoder,
            track_id,
            ..
        } = open_reader(self.bytes.clone(), self.extension)?;
        self.format = format;
        self.decoder = decoder;
        self.track_id = track_id;
        self.finished = false;
        Ok(())
    }
}

/// A [`crate::live::DecoderOps`] decoder reading a [`crate::live::BytePipe`]
/// as its bytes arrive: the container is probed from whatever has landed,
/// the format is learned from the first audio packet (a stream carries no
/// manifest), and packets decode as they come. A rewind or a loop restart
/// needs a fresh probe from byte zero, which the pump's factory does by
/// opening another [`LiveDecoder`].
pub struct LiveDecoder {
    format: Box<dyn FormatReader + 'static>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    sample_rate: u32,
    channels: u16,
    scratch: Vec<f32>,
    pending: Vec<f32>,
    finished: bool,
}

impl LiveDecoder {
    /// Probe `pipe` as an `extension` track and decode its first packet to
    /// learn the format. Errors mean the stream is not playable music.
    pub fn open(pipe: &crate::live::BytePipe, extension: &str) -> Result<Self, String> {
        let source = symphonia::core::io::ReadOnlySource::new(crate::live::PipeSource {
            pipe: pipe.clone(),
        });
        let Opened {
            mut format,
            mut decoder,
            track_id,
            ..
        } = open_media(Box::new(source), Some(extension))?;
        let mut pending: Vec<f32> = Vec::new();
        loop {
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Err(no_audio()),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Err(no_audio());
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != track_id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count() as u16;
                    let rate = buf.spec().rate();
                    if ch == 0 || rate == 0 {
                        return Err("the first packet carries no audio format".into());
                    }
                    let mut first = vec![0.0f32; buf.samples_interleaved()];
                    buf.copy_to_slice_interleaved(&mut first);
                    pending.extend(
                        first
                            .into_iter()
                            .map(|v| if v.is_finite() { v } else { 0.0 }),
                    );
                    if !pending.is_empty() {
                        return Ok(Self {
                            format,
                            decoder,
                            track_id,
                            sample_rate: rate,
                            channels: ch,
                            scratch: Vec::new(),
                            pending,
                            finished: false,
                        });
                    }
                    // An empty first packet: keep looking for one with samples.
                }
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

impl crate::live::DecoderOps for LiveDecoder {
    fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if !self.pending.is_empty() {
            out.append(&mut self.pending);
            return Ok(true);
        }
        if self.finished {
            return Ok(false);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => {
                    self.finished = true;
                    return Ok(false);
                }
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    self.finished = true;
                    return Ok(false);
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count() as u16;
                    if ch != self.channels || buf.spec().rate() != self.sample_rate {
                        return Err("stream format differs from the first packet".into());
                    }
                    self.scratch.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut self.scratch);
                    out.extend(
                        self.scratch
                            .iter()
                            .map(|v| if v.is_finite() { *v } else { 0.0 }),
                    );
                    return Ok(true);
                }
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }
}

fn no_audio() -> String {
    "the stream ended before any audio arrived".into()
}

/// Peak and RMS over interleaved samples.
pub fn peak_rms(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut peak = 0f32;
    let mut sum = 0f64;
    for &s in samples {
        peak = peak.max(s.abs());
        sum += f64::from(s) * f64::from(s);
    }
    (peak, (sum / samples.len() as f64).sqrt() as f32)
}
