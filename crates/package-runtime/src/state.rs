//! Server-owned, namespaced package state.
//!
//! Each package owns one namespace: server-wide keys and per-player keys.
//! Players are keyed by their durable identity ([`PlayerKey`]), so state
//! survives reconnects and, through [`Store::save`], host restarts. Only the
//! server writes it; clients receive the keys a package marks public.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
};

pub const STORE_SCHEMA: u32 = 1;
/// The most bytes one state value may hold.
pub const MAX_VALUE_BYTES: usize = 4096;
const MAX_STORE_BYTES: usize = 64 * 1024 * 1024;
/// State one player may hold in one package.
pub const MAX_PLAYER_STATE_BYTES: usize = 64 * 1024;
/// A package's server-wide state.
pub const MAX_GLOBAL_STATE_BYTES: usize = 256 * 1024;
/// All package state together, as counted by [`stored_size`]: the store
/// file's limit less room for its framing, so anything admitted can be
/// saved (stress campaign W7).
pub const MAX_STATE_BYTES: usize = MAX_STORE_BYTES - 1024 * 1024;

/// Exact compact JSON byte count without an allocated serialized copy. The
/// writer stops immediately on overflow, never stores payload bytes, and
/// uses the same serde_json escaping/number rules as the actual store.
struct JsonCount {
    bytes: usize,
    limit: usize,
    exceeded: bool,
}
impl Write for JsonCount {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self
            .bytes
            .checked_add(data.len())
            .filter(|n| *n <= self.limit)
        {
            Some(n) => {
                self.bytes = n;
                Ok(data.len())
            }
            None => {
                self.exceeded = true;
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "JSON exceeds byte limit",
                ))
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn json_size(value: &impl Serialize, limit: usize) -> Result<Option<usize>> {
    let mut count = JsonCount {
        bytes: 0,
        limit,
        exceeded: false,
    };
    let result = serde_json::to_writer(&mut count, value);
    if count.exceeded {
        return Ok(None);
    }
    result?;
    Ok(Some(count.bytes))
}

/// What one map of values adds to the store file, including its key and
/// punctuation: the unit package state is budgeted in.
pub fn stored_size(values: &BTreeMap<String, Value>) -> usize {
    if values.is_empty() {
        return 0;
    }
    json_size(values, usize::MAX)
        .ok()
        .flatten()
        .unwrap_or(usize::MAX)
        .saturating_add(96)
}

/// The durable key a player's package state is stored under.
///
/// Today this is the player's verified public-key principal (hex) when the
/// transport proved one, otherwise a per-session fallback that does not
/// survive a reconnect. It is one small type so the platform's player
/// identity can replace it without touching package state.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PlayerKey(pub String);
impl PlayerKey {
    pub fn principal(bytes: &[u8; 32]) -> Self {
        Self(format!(
            "principal:{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ))
    }
    pub fn session(owner: u64) -> Self {
        Self(format!("session:{owner}"))
    }
    pub fn durable(&self) -> bool {
        self.0.strip_prefix("principal:").is_some_and(|hex| {
            hex.len() == 64
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    }
    fn valid(&self) -> bool {
        self.durable()
            || self.0.strip_prefix("session:").is_some_and(|number| {
                number
                    .parse::<u64>()
                    .is_ok_and(|owner| owner > 0 && number == owner.to_string())
            })
    }
    /// A short name rules may file a player's saved data under
    /// (`player.uid`, a host data key or map key): `p` and 24 hex digits
    /// of their principal, the same every visit; else `s` and their
    /// session, which a reconnect changes.
    pub fn uid(&self) -> String {
        match self.0.strip_prefix("principal:") {
            Some(hex) => format!("p{}", &hex[..hex.floor_char_boundary(hex.len().min(24))]),
            None => format!(
                "s{}",
                self.0
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect::<String>()
            ),
        }
    }
}

/// Values are JSON scalars, short strings, and small arrays or objects.
pub fn check_value(value: &Value) -> Result<()> {
    fn fits_depth(v: &Value, left: usize) -> bool {
        match v {
            Value::Array(a) => left > 0 && a.iter().all(|v| fits_depth(v, left - 1)),
            Value::Object(o) => left > 0 && o.values().all(|v| fits_depth(v, left - 1)),
            _ => true,
        }
    }
    ensure!(fits_depth(value, 4), "state values nest at most 4 deep");
    ensure!(
        json_size(value, MAX_VALUE_BYTES)?.is_some(),
        "a state value is at most {MAX_VALUE_BYTES} bytes"
    );
    if let Value::Number(n) = value {
        ensure!(
            n.as_f64().is_some_and(f64::is_finite),
            "numbers must be finite"
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Namespace {
    pub global: BTreeMap<String, Value>,
    pub players: BTreeMap<PlayerKey, BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    pub namespaces: BTreeMap<String, Namespace>,
}

#[derive(Deserialize)]
struct SavedStore {
    schema_version: u32,
    store: Store,
}

#[derive(Serialize)]
struct SavedStoreRef<'a> {
    schema_version: u32,
    store: &'a Store,
}

impl Store {
    /// Every namespace's state as [`stored_size`] counts it.
    pub fn stored_size(&self) -> usize {
        self.namespaces.iter().fold(0usize, |total, (id, ns)| {
            ns.players.values().fold(
                total
                    .saturating_add(id.len())
                    .saturating_add(64)
                    .saturating_add(stored_size(&ns.global)),
                |sum, map| sum.saturating_add(stored_size(map)),
            )
        })
    }
    pub fn namespace(&self, package: &str) -> Option<&Namespace> {
        self.namespaces.get(package)
    }
    pub fn namespace_mut(&mut self, package: &str) -> &mut Namespace {
        self.namespaces.entry(package.into()).or_default()
    }
    pub fn player(&self, package: &str, player: &PlayerKey, key: &str) -> Option<&Value> {
        self.namespaces.get(package)?.players.get(player)?.get(key)
    }
    pub fn global(&self, package: &str, key: &str) -> Option<&Value> {
        self.namespaces.get(package)?.global.get(key)
    }
    /// Only persisted keys of durable players, and persisted global keys.
    pub fn persistent(&self, set: &crate::Catalog) -> Self {
        let mut out = Self::default();
        for (package, ns) in &self.namespaces {
            let Some(schema) = set
                .packages
                .get(package)
                .and_then(|p| p.behaviour.as_ref())
                .map(|b| &b.state)
            else {
                continue;
            };
            let target = out.namespace_mut(package);
            target.global = ns
                .global
                .iter()
                .filter(|(k, _)| schema.global.get(*k).is_some_and(|d| d.persist))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (player, values) in ns.players.iter().filter(|(p, _)| p.durable()) {
                let kept: BTreeMap<_, _> = values
                    .iter()
                    .filter(|(k, _)| schema.player.get(*k).is_some_and(|d| d.persist))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                if !kept.is_empty() {
                    target.players.insert(player.clone(), kept);
                }
            }
        }
        out
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(&SavedStoreRef {
            schema_version: STORE_SCHEMA,
            store: self,
        })?;
        ensure!(
            bytes.len() <= MAX_STORE_BYTES,
            "package state exceeds 64 MiB"
        );
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() <= MAX_STORE_BYTES,
            "package state exceeds 64 MiB"
        );
        let saved: SavedStore =
            serde_json::from_slice(bytes).context("Package state file is damaged")?;
        ensure!(
            saved.schema_version == STORE_SCHEMA,
            "Unsupported package state schema"
        );
        saved.store.validate_limits()?;
        Ok(saved.store)
    }
    /// Hard on-disk value and identity constraints shared by both save
    /// formats. Per-map/total growth quotas are enforced when committing a
    /// new value; loading older over-budget state is intentionally allowed
    /// so the host can shrink it without losing existing progress.
    pub fn validate_limits(&self) -> Result<()> {
        for (package, ns) in &self.namespaces {
            ensure!(
                bri_package::id::namespace_problem(package).is_none(),
                "Invalid saved package namespace"
            );
            ensure!(
                ns.players.keys().all(PlayerKey::valid),
                "Invalid saved player identity"
            );
            for v in ns
                .global
                .values()
                .chain(ns.players.values().flat_map(|m| m.values()))
            {
                check_value(v)?;
            }
        }
        Ok(())
    }
    /// Crash-safe write through a temporary file.
    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        let bytes = self.encode()?;
        Ok(bri_files::replace(path, &bytes)?)
    }
    pub fn load(path: &std::path::Path) -> Result<Self> {
        match std::fs::File::open(path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(MAX_STORE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)?;
                Self::decode(&bytes)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).context("Could not read package state"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_count_preserves_exact_store_bytes_and_value_boundaries() {
        let values = [
            serde_json::json!(null),
            serde_json::json!(true),
            serde_json::json!(-42.5),
            serde_json::json!("quoted \" \\ \n \u{0} café 🐈"),
            serde_json::json!({"key\n":[1, false, {"nested": []}]}),
        ];
        for value in &values {
            let expected = serde_json::to_vec(value).unwrap().len();
            assert_eq!(json_size(value, expected).unwrap(), Some(expected));
            assert_eq!(json_size(value, expected - 1).unwrap(), None);
            assert!(check_value(value).is_ok());
        }
        let map: BTreeMap<String, Value> = values
            .into_iter()
            .enumerate()
            .map(|(i, v)| (format!("key-{i}\n"), v))
            .collect();
        assert_eq!(
            stored_size(&map),
            serde_json::to_vec(&map).unwrap().len() + 96
        );
        assert_eq!(stored_size(&BTreeMap::new()), 0);
        assert!(check_value(&Value::String("x".repeat(MAX_VALUE_BYTES - 2))).is_ok());
        assert!(check_value(&Value::String("x".repeat(MAX_VALUE_BYTES - 1))).is_err());
        assert!(check_value(&serde_json::json!([[[[]]]])).is_ok());
        assert!(
            check_value(&serde_json::json!([[[[[]]]]]))
                .unwrap_err()
                .to_string()
                .contains("4 deep")
        );
    }

    #[test]
    fn saved_identity_keys_are_canonical_and_uid_is_safe_for_arbitrary_input() {
        let key = PlayerKey::principal(&[7; 32]);
        assert!(key.valid() && key.durable());
        assert!(PlayerKey::session(12).valid());
        let malformed = PlayerKey(format!("principal:{}\u{e9}", "x".repeat(23)));
        assert!(!malformed.valid() && !malformed.durable());
        assert!(malformed.uid().starts_with('p'));
        let mut store = Store::default();
        store
            .namespace_mut("probe")
            .players
            .insert(malformed, BTreeMap::new());
        assert!(Store::decode(&store.encode().unwrap()).is_err());
    }

    #[test]
    fn store_file_roundtrips_through_shared_atomic_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let mut store = Store::default();
        store
            .namespace_mut("probe")
            .global
            .insert("g".into(), serde_json::json!(1));
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), store);
        store
            .namespace_mut("probe")
            .global
            .insert("g".into(), serde_json::json!(2));
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), store);
    }
}
