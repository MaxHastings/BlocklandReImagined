//! The parts of a glTF 2.0 file the importer reads: the JSON document, its
//! buffers (the GLB binary chunk, `data:` URIs or files beside a `.gltf`)
//! and typed accessor data. Nothing here knows about the native model.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::path::Path;

/// Largest model file read, and largest buffer a `.gltf` may name.
const MAX_BYTES: u64 = 256 << 20;

pub struct Document {
    pub json: Value,
    buffers: Vec<Vec<u8>>,
}

impl Document {
    /// Read a `.glb` or a `.gltf` (whose buffers and images may be files
    /// beside it, never outside its folder).
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = bri_files::read_file_bounded(path, MAX_BYTES)
            .with_context(|| format!("Reading {}", path.display()))?;
        let folder = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Self::from_bytes(&bytes, Some(folder))
    }

    pub fn from_bytes(bytes: &[u8], folder: Option<&Path>) -> Result<Self> {
        ensure!(bytes.len() as u64 <= MAX_BYTES, "glTF exceeds 256 MiB");
        let (json, mut bin) = if bytes.starts_with(b"glTF") {
            glb(bytes)?
        } else {
            (bytes, None)
        };
        let json: Value = serde_json::from_slice(json).context("the glTF JSON does not read")?;
        let version = json["asset"]["version"].as_str().unwrap_or_default();
        ensure!(
            version.starts_with("2."),
            "glTF version {version:?} is not supported: export glTF 2.0"
        );
        if let Some(required) = json["extensionsRequired"].as_array() {
            let known = ["KHR_materials_unlit", "KHR_texture_transform"];
            for ext in required.iter().filter_map(Value::as_str) {
                ensure!(
                    known.contains(&ext),
                    "the model requires the {ext} extension, which the importer does not read: turn off compression (Draco, meshopt) and KTX/WebP textures in the exporter"
                );
            }
        }
        let mut buffers = Vec::new();
        let mut remaining = MAX_BYTES;
        for (i, buffer) in array(&json, "buffers").iter().enumerate() {
            let length = buffer["byteLength"]
                .as_u64()
                .context("Buffer lacks byteLength")?;
            ensure!(length <= remaining, "glTF aggregate buffer budget exceeded");
            let data = match buffer["uri"].as_str() {
                None => bin
                    .take()
                    .filter(|data| data.len() as u64 <= remaining)
                    .map(<[u8]>::to_vec)
                    .with_context(|| format!("buffer {i} has no data: export a .glb"))?,
                Some(uri) => {
                    resource(uri, folder, remaining).with_context(|| format!("buffer {i}"))?
                }
            };
            ensure!(
                data.len() as u64 >= length,
                "buffer {i} is shorter than its byteLength"
            );
            remaining = remaining
                .checked_sub(data.len() as u64)
                .context("glTF aggregate buffer budget exceeded")?;
            // GLB may pad the final chunk; no view may address padding.
            let mut data = data;
            data.truncate(usize::try_from(length)?);
            buffers.push(data);
        }
        Ok(Self { json, buffers })
    }

    /// An image's encoded bytes (PNG or JPEG), from a buffer view or a URI.
    pub fn image(&self, index: usize, folder: Option<&Path>) -> Result<Vec<u8>> {
        let image = &array(&self.json, "images")
            .get(index)
            .with_context(|| format!("image {index} does not exist"))?;
        if let Some(view) = image["bufferView"].as_u64() {
            let (bytes, _) = self.view(view as usize)?;
            return Ok(bytes.to_vec());
        }
        let uri = image["uri"]
            .as_str()
            .with_context(|| format!("image {index} has no data"))?;
        resource(uri, folder, MAX_BYTES)
    }

    fn view(&self, index: usize) -> Result<(&[u8], Option<usize>)> {
        let view = array(&self.json, "bufferViews")
            .get(index)
            .with_context(|| format!("buffer view {index} does not exist"))?;
        let buffer = self
            .buffers
            .get(view["buffer"].as_u64().unwrap_or(u64::MAX) as usize)
            .with_context(|| format!("buffer view {index} names no buffer"))?;
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().unwrap_or(0) as usize;
        let bytes = buffer
            .get(offset..offset.checked_add(length).context("view overflow")?)
            .with_context(|| format!("buffer view {index} runs past its buffer"))?;
        Ok((bytes, view["byteStride"].as_u64().map(|s| s as usize)))
    }

    /// A compiled model allocates decoded rows once per authored array.
    /// Its views are disjoint so aliases cannot amplify a small buffer.
    pub(crate) fn check_disjoint_packed_views(
        &self,
        indices: impl IntoIterator<Item = usize>,
    ) -> Result<()> {
        let mut ranges = Vec::new();
        for index in indices {
            let view = array(&self.json, "accessors")
                .get(index)
                .and_then(|a| a["bufferView"].as_u64())
                .context("Compiled model accessor has no view")?;
            let (bytes, _) = self.view(view as usize)?;
            let start = bytes.as_ptr() as usize;
            ranges.push((start, start + bytes.len()));
        }
        ranges.sort_unstable();
        ensure!(
            ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0),
            "Compiled model has overlapping buffer views"
        );
        Ok(())
    }

    /// Packed accessor emitted by the model compiler. Check the whole range
    /// before allocating decoded geometry.
    pub(crate) fn packed_rows(
        &self,
        index: usize,
        component: u64,
        width: usize,
        component_size: usize,
    ) -> Result<std::slice::ChunksExact<'_, u8>> {
        let accessor = array(&self.json, "accessors")
            .get(index)
            .context("Missing accessor")?;
        let kind = ["SCALAR", "VEC2", "VEC3", "VEC4"][width - 1];
        ensure!(
            accessor["type"] == kind && accessor["componentType"] == component,
            "Compiled model accessor {index} has the wrong layout"
        );
        ensure!(
            accessor.get("sparse").is_none(),
            "Sparse compiled model accessor"
        );
        let offset = accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let view = accessor["bufferView"]
            .as_u64()
            .context("Compiled model accessor has no view")?;
        let count = accessor["count"]
            .as_u64()
            .context("Compiled model accessor has no count")?;
        let (bytes, stride) = self.view(view as usize)?;
        let row = width * component_size;
        ensure!(
            stride.is_none_or(|s| s == row),
            "Compiled model accessor is interleaved"
        );
        let end = usize::try_from(count)?
            .checked_mul(row)
            .and_then(|n| n.checked_add(offset))
            .context("Compiled model accessor overflows")?;
        let packed = bytes
            .get(offset..end)
            .context("Compiled model accessor exceeds its view")?;
        Ok(packed.chunks_exact(row))
    }

    /// The count and component width of a supported accessor.
    pub fn accessor_layout(&self, index: usize) -> Result<(usize, usize)> {
        let accessor = array(&self.json, "accessors")
            .get(index)
            .with_context(|| format!("accessor {index} does not exist"))?;
        let count = usize::try_from(
            accessor["count"]
                .as_u64()
                .context("accessor without count")?,
        )?;
        ensure!(count <= 1 << 24, "accessor {index} is too large");
        let width = match accessor["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            other => bail!("accessor {index} has unsupported type {other:?}"),
        };
        Ok((count, width))
    }

    /// Bind a typed glTF attribute to the semantic consumer before allocation.
    fn check_layout(&self, index: usize, widths: &[usize], count: Option<usize>) -> Result<()> {
        let (rows, width) = self.accessor_layout(index)?;
        ensure!(
            widths.contains(&width) && count.is_none_or(|expected| expected == rows),
            "accessor {index} layout does not match its attribute (got {rows}x{width})"
        );
        Ok(())
    }

    pub fn floats_attribute(
        &self,
        index: usize,
        widths: &[usize],
        count: Option<usize>,
    ) -> Result<Vec<Vec<f32>>> {
        self.check_layout(index, widths, count)?;
        self.floats(index)
    }

    pub fn uints_attribute(
        &self,
        index: usize,
        widths: &[usize],
        count: Option<usize>,
    ) -> Result<Vec<Vec<u32>>> {
        self.check_layout(index, widths, count)?;
        self.uints(index)
    }

    /// Accessor `index` as rows of floats (normalized integers scaled to
    /// 0..1 or -1..1, plain integers as their values).
    pub fn floats(&self, index: usize) -> Result<Vec<Vec<f32>>> {
        let rows = self.read(index, |c, n| match (c, n) {
            (Component::F32(v), _) => v,
            (Component::U8(v), true) => v as f32 / 255.0,
            (Component::I8(v), true) => (v as f32 / 127.0).max(-1.0),
            (Component::U16(v), true) => v as f32 / 65535.0,
            (Component::I16(v), true) => (v as f32 / 32767.0).max(-1.0),
            (Component::U32(v), true) => v as f32 / u32::MAX as f32,
            (Component::U8(v), false) => v as f32,
            (Component::I8(v), false) => v as f32,
            (Component::U16(v), false) => v as f32,
            (Component::I16(v), false) => v as f32,
            (Component::U32(v), false) => v as f32,
        })?;
        ensure!(
            rows.iter().flatten().all(|v| v.is_finite()),
            "accessor {index} holds non-finite numbers"
        );
        Ok(rows)
    }

    /// Read real unsigned integer accessors without rounding through f32.
    pub fn uints(&self, index: usize) -> Result<Vec<Vec<u32>>> {
        let accessor = array(&self.json, "accessors")
            .get(index)
            .context("Missing accessor")?;
        ensure!(
            matches!(accessor["componentType"].as_u64(), Some(5121 | 5123 | 5125)),
            "accessor {index} must use unsigned integer components"
        );
        self.read(index, |c, _| match c {
            Component::U8(v) => u32::from(v),
            Component::U16(v) => u32::from(v),
            Component::U32(v) => v,
            _ => unreachable!("validated unsigned component"),
        })
    }

    fn read<T: Copy + Default>(
        &self,
        index: usize,
        convert: impl Fn(Component, bool) -> T,
    ) -> Result<Vec<Vec<T>>> {
        let accessor = array(&self.json, "accessors")
            .get(index)
            .with_context(|| format!("accessor {index} does not exist"))?;
        let (count, width) = self.accessor_layout(index)?;
        let kind = accessor["componentType"].as_u64().unwrap_or(0);
        let size = component_size(kind)
            .with_context(|| format!("accessor {index} has unknown componentType {kind}"))?;
        let normalized = accessor["normalized"].as_bool().unwrap_or(false);
        // A row Vec is substantially larger than a packed byte. Bound the
        // actual materialized allocation, not only encoded row count.
        let decoded = count
            .checked_mul(std::mem::size_of::<Vec<T>>() + width * std::mem::size_of::<T>())
            .context("accessor decoded size overflow")?;
        ensure!(
            decoded as u64 <= MAX_BYTES,
            "accessor {index} exceeds decoded byte budget"
        );

        // Validate every range before materializing rows, including sparse
        // attributes that have no base buffer at all.
        let base = if let Some(view) = accessor["bufferView"].as_u64() {
            let (bytes, stride) = self.view(usize::try_from(view)?)?;
            let offset = usize::try_from(accessor["byteOffset"].as_u64().unwrap_or(0))?;
            let stride = stride.unwrap_or(size * width);
            let bytes =
                accessed(bytes, offset, stride, count, size * width).with_context(|| {
                    format!("accessor {index} runs past its buffer view or has invalid stride")
                })?;
            Some((bytes, stride))
        } else {
            None
        };
        let sparse = if let Some(sparse) = accessor.get("sparse") {
            let n = usize::try_from(
                sparse["count"]
                    .as_u64()
                    .context("sparse accessor lacks count")?,
            )?;
            ensure!(n <= count, "sparse count exceeds accessor count");
            let (ib, _) = self.view(usize::try_from(
                sparse["indices"]["bufferView"]
                    .as_u64()
                    .context("sparse index view")?,
            )?)?;
            let ikind = sparse["indices"]["componentType"].as_u64().unwrap_or(0);
            ensure!(
                matches!(ikind, 5121 | 5123 | 5125),
                "sparse indices must be unsigned"
            );
            let isize = component_size(ikind).context("sparse index type")?;
            let ioff = usize::try_from(sparse["indices"]["byteOffset"].as_u64().unwrap_or(0))?;
            let (vb, _) = self.view(usize::try_from(
                sparse["values"]["bufferView"]
                    .as_u64()
                    .context("sparse values view")?,
            )?)?;
            let voff = usize::try_from(sparse["values"]["byteOffset"].as_u64().unwrap_or(0))?;
            let ib = accessed(ib, ioff, isize, n, isize).context("sparse indices")?;
            let vb = accessed(vb, voff, size * width, n, size * width).context("sparse values")?;
            Some((ib, ikind, isize, vb))
        } else {
            None
        };
        let mut rows = vec![vec![T::default(); width]; count];
        if let Some((bytes, stride)) = base {
            for (i, row) in rows.iter_mut().enumerate() {
                for (j, value) in row.iter_mut().enumerate() {
                    let at = i * stride + j * size;
                    *value = convert(component(kind, &bytes[at..at + size]), normalized);
                }
            }
        }
        if let Some((ib, ikind, isize, vb)) = sparse {
            let mut previous = None;
            for (k, raw) in ib.chunks_exact(isize).enumerate() {
                let target = match component(ikind, raw) {
                    Component::U8(v) => v as usize,
                    Component::U16(v) => v as usize,
                    Component::U32(v) => usize::try_from(v)?,
                    _ => unreachable!("validated sparse index type"),
                };
                ensure!(
                    previous.is_none_or(|old| old < target),
                    "sparse indices are not strictly increasing"
                );
                previous = Some(target);
                let row = rows.get_mut(target).context("sparse index out of range")?;
                for (j, value) in row.iter_mut().enumerate() {
                    let at = (k * width + j) * size;
                    *value = convert(component(kind, &vb[at..at + size]), normalized);
                }
            }
        }
        Ok(rows)
    }
}

/// Slice a validated strided range, including the final row but not the
/// padding after it. All calculations are checked before allocation/indexing.
fn accessed(bytes: &[u8], offset: usize, stride: usize, count: usize, row: usize) -> Result<&[u8]> {
    ensure!(stride >= row, "stride is shorter than row");
    let span = if count == 0 {
        0
    } else {
        (count - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(row))
            .context("accessor span overflow")?
    };
    bytes
        .get(offset..offset.checked_add(span).context("accessor end overflow")?)
        .context("accessor exceeds view")
}

pub fn array<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json[key].as_array().map_or(&[], Vec::as_slice)
}

enum Component {
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    U32(u32),
    F32(f32),
}
fn component_size(kind: u64) -> Option<usize> {
    Some(match kind {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return None,
    })
}
fn component(kind: u64, raw: &[u8]) -> Component {
    match kind {
        5120 => Component::I8(raw[0] as i8),
        5121 => Component::U8(raw[0]),
        5122 => Component::I16(i16::from_le_bytes([raw[0], raw[1]])),
        5123 => Component::U16(u16::from_le_bytes([raw[0], raw[1]])),
        5125 => Component::U32(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
        _ => Component::F32(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
    }
}

/// The JSON and binary chunks of a GLB container.
fn glb(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>)> {
    let word = |at: usize| -> Result<u32> {
        let b = bytes.get(at..at + 4).context("the .glb is cut short")?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    ensure!(word(4)? == 2, "the .glb is not glTF 2.0");
    let length = word(8)? as usize;
    ensure!(length == bytes.len(), "GLB length does not match the file");
    let (mut at, mut json, mut bin) = (12, None, None);
    while at + 8 <= length {
        let size = word(at)? as usize;
        let kind = word(at + 4)?;
        let data = bytes
            .get(at + 8..at + 8 + size)
            .filter(|_| size.is_multiple_of(4))
            .context("a .glb chunk runs past the file or is misaligned")?;
        match kind {
            0x4E4F_534A if json.is_none() => json = Some(data),
            0x004E_4942 if bin.is_none() => bin = Some(data),
            _ => {}
        }
        at += 8 + size.div_ceil(4) * 4;
    }
    ensure!(at == length, "GLB has an incomplete chunk header");
    Ok((json.context("the .glb has no JSON chunk")?, bin))
}

/// A buffer or image URI: embedded base64 data, or a file in `folder`.
fn resource(uri: &str, folder: Option<&Path>, limit: u64) -> Result<Vec<u8>> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let (_, data) = rest
            .split_once(";base64,")
            .context("only base64 data URIs are read")?;
        return base64(data, limit);
    }
    let folder = folder.context("an embedded model cannot name outside files")?;
    let name = percent_decode(uri).replace('\\', "/");
    ensure!(
        !name.is_empty()
            && !name.starts_with('/')
            && !name.contains(':')
            && name.split('/').all(|part| part != ".."),
        "{uri} is outside the model's folder"
    );
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let root = folder.canonicalize()?;
    let path = root
        .join(&name)
        .canonicalize()
        .with_context(|| format!("{uri} is missing"))?;
    ensure!(
        path.starts_with(&root),
        "{uri} resolves outside the model's folder"
    );
    Ok(bri_files::read_file_bounded(&path, limit)?)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(data: &str, limit: u64) -> Result<Vec<u8>> {
    let mut out =
        Vec::with_capacity((data.len() * 3 / 4).min(usize::try_from(limit).unwrap_or(usize::MAX)));
    let (mut acc, mut bits) = (0u32, 0);
    for c in data
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => bail!("invalid base64 data"),
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            ensure!(
                (out.len() as u64) < limit,
                "glTF resource exceeds byte budget"
            );
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_percent_decoding() {
        assert_eq!(
            base64("aGVsbG8gd29ybGQ=", MAX_BYTES).unwrap(),
            b"hello world"
        );
        assert_eq!(base64("AAEC/w==", MAX_BYTES).unwrap(), [0, 1, 2, 255]);
        assert_eq!(percent_decode("my%20tex.png"), "my tex.png");
        assert!(base64("AAEC/w==", 3).is_err());
        assert!(accessed(&[0; 8], usize::MAX, 4, 2, 4).is_err());
        assert!(accessed(&[0; 8], 0, 2, 2, 4).is_err());
    }

    #[test]
    fn unsigned_indices_keep_bits_and_bad_ranges_fail_before_allocation() {
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"data:application/octet-stream;base64,AQAAAg=="}],"bufferViews":[{"buffer":0,"byteLength":4}],"accessors":[{"bufferView":0,"count":1,"componentType":5125,"type":"SCALAR"},{"bufferView":0,"count":16777216,"componentType":5126,"type":"MAT4"},{"bufferView":0,"byteOffset":18446744073709551615,"count":1,"componentType":5125,"type":"SCALAR"}]}"#;
        let doc = Document::from_bytes(json, None).unwrap();
        assert_eq!(doc.uints(0).unwrap(), vec![vec![33_554_433]]);
        // The huge count is refused by the decoded-byte budget, which runs
        // before any row materialization: the message pins that ordering.
        let budget = doc.floats(1).err().unwrap().to_string();
        assert!(
            budget.contains("decoded byte budget"),
            "the crafted accessor must fail the budget, not a later stage: {budget}"
        );
        assert!(doc.uints(2).is_err());
        assert!(doc.uints(1).is_err());
    }

    /// A sparse accessor with no base buffer still has its index and value
    /// ranges validated before any row is materialized: an index view the
    /// sparse range runs past is refused, not read.
    #[test]
    fn sparse_ranges_are_checked_before_materializing() {
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":1,"uri":"data:application/octet-stream;base64,AA=="}],"bufferViews":[{"buffer":0,"byteLength":1},{"buffer":0,"byteLength":1}],"accessors":[{"count":1,"componentType":5126,"type":"SCALAR","sparse":{"count":1,"indices":{"bufferView":1,"componentType":5125,"byteOffset":0},"values":{"bufferView":1,"componentType":5126,"byteOffset":0}}}]}"#;
        let doc = Document::from_bytes(json, None).unwrap();
        let err = doc.floats(0).err().unwrap().to_string();
        assert!(err.contains("sparse indices"), "{err}");
    }

    #[test]
    fn aggregate_buffer_budget_checks_declared_length() {
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":1,"uri":"data:application/octet-stream;base64,AA=="},{"byteLength":268435456,"uri":"data:application/octet-stream;base64,AA=="}]}"#;
        let error = Document::from_bytes(json, None).err().unwrap().to_string();
        assert!(error.contains("aggregate buffer budget"), "{error}");
    }

    #[test]
    fn a_compressed_model_is_refused_with_the_fix() {
        let json =
            br#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"]}"#;
        let err = Document::from_bytes(json, None).err().unwrap().to_string();
        assert!(err.contains("Draco"), "{err}");
    }
}
