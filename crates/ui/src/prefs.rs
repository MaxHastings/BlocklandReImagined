//! `$pref::` values with TorqueScript's case-insensitive names. Stock
//! defaults come from the UI pack; user overrides live in `Settings::prefs`.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Prefs {
    defaults: BTreeMap<String, (String, String)>,
    values: BTreeMap<String, (String, String)>,
    /// Bumped by every override change. A per-event reader — the client's
    /// dispatch runs on every input event — gates work that snapshots the
    /// settings on this, so typing does not re-read what did not move.
    revision: u64,
}

/// The maps are the state; the revision only counts edits, so two prefs
/// with the same values are equal no matter how they got there.
impl PartialEq for Prefs {
    fn eq(&self, other: &Self) -> bool {
        self.defaults == other.defaults && self.values == other.values
    }
}

fn norm(key: &str) -> String {
    let k = key.trim_start_matches('$').to_ascii_lowercase();
    format!("${k}")
}

impl Prefs {
    pub fn new(defaults: &BTreeMap<String, String>, overrides: &BTreeMap<String, String>) -> Self {
        let mut p = Prefs::default();
        for (k, v) in defaults {
            p.defaults.insert(norm(k), (k.clone(), v.clone()));
        }
        for (k, v) in overrides {
            p.values.insert(norm(k), (k.clone(), v.clone()));
        }
        p
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        let n = norm(key);
        self.values
            .get(&n)
            .or_else(|| self.defaults.get(&n))
            .map(|(_, v)| v.as_str())
    }
    pub fn str_or<'a>(&'a self, key: &str, d: &'a str) -> &'a str {
        self.get(key).unwrap_or(d)
    }
    /// TorqueScript truthiness: non-zero number or non-empty non-numeric.
    pub fn bool_or(&self, key: &str, d: bool) -> bool {
        match self.get(key) {
            None => d,
            Some(v) => match v.trim().parse::<f64>() {
                Ok(n) => n != 0.0,
                Err(_) => !v.trim().is_empty(),
            },
        }
    }
    pub fn f32_or(&self, key: &str, d: f32) -> f32 {
        self.get(key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(d)
    }
    pub fn i64_or(&self, key: &str, d: i64) -> i64 {
        self.get(key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map_or(d, |v| v as i64)
    }
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.revision += 1;
        self.values
            .insert(norm(key), (key.to_string(), value.into()));
    }
    pub fn set_bool(&mut self, key: &str, v: bool) {
        self.set(key, if v { "1" } else { "0" });
    }
    /// User overrides (for `Settings::prefs`).
    pub fn overrides(&self) -> BTreeMap<String, String> {
        self.values
            .values()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
    /// Every known name (stock defaults and user overrides), as first spelled.
    pub fn keys(&self) -> Vec<String> {
        let mut keys: BTreeMap<&String, &String> = BTreeMap::new();
        for (n, (k, _)) in self.defaults.iter().chain(&self.values) {
            keys.entry(n).or_insert(k);
        }
        keys.into_values().cloned().collect()
    }
    /// The stock spelling of a pref name, if it has one.
    pub fn canonical(&self, key: &str) -> Option<&str> {
        let n = norm(key);
        self.defaults
            .get(&n)
            .or_else(|| self.values.get(&n))
            .map(|(k, _)| k.as_str())
    }
    /// Whether the user set `key` (as opposed to a stock default or nothing).
    pub fn is_set(&self, key: &str) -> bool {
        self.values.contains_key(&norm(key))
    }
    pub fn reset(&mut self, key: &str) {
        self.revision += 1;
        self.values.remove(&norm(key));
    }
    /// Bumped by every [`Prefs::set`] and [`Prefs::reset`], so a caller can
    /// tell whether the overrides moved since it last read them.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_with_defaults() {
        let d = BTreeMap::from([("$pref::HUD::HideBrickBox".to_string(), "1".to_string())]);
        let mut p = Prefs::new(&d, &BTreeMap::new());
        assert!(p.bool_or("$Pref::Hud::hidebrickbox", false));
        p.set_bool("$pref::hud::HideBrickBox", false);
        assert!(!p.bool_or("$pref::HUD::HideBrickBox", true));
        assert_eq!(p.overrides().len(), 1);
        assert_eq!(p.f32_or("$missing", 0.5), 0.5);
        p.set("$pref::Other::Thing", "x");
        assert_eq!(
            p.keys(),
            ["$pref::HUD::HideBrickBox", "$pref::Other::Thing"]
        );
        assert_eq!(
            p.canonical("$PREF::hud::hidebrickbox"),
            Some("$pref::HUD::HideBrickBox")
        );
    }

    #[test]
    fn revision_moves_with_every_override_change() {
        let mut p = Prefs::new(&BTreeMap::new(), &BTreeMap::new());
        let still = p.revision();
        assert!(p.get("$pref::Nothing").is_none());
        assert!(p.overrides().is_empty());
        assert!(p.keys().is_empty());
        assert_eq!(p.revision(), still, "reading never moves it");
        p.set("$pref::One::Key", "1");
        assert_eq!(p.revision(), still + 1);
        p.set_bool("$pref::One::Key", true);
        assert_eq!(p.revision(), still + 2);
        p.reset("$pref::One::Key");
        assert_eq!(p.revision(), still + 3);
        // Two prefs with the same maps are equal whatever their
        // revisions: the revision counts edits, it is not state.
        let mut twin = Prefs::new(&BTreeMap::new(), &BTreeMap::new());
        twin.set("$pref::One::Key", "1");
        twin.reset("$pref::One::Key");
        assert_eq!(p, twin);
        assert_ne!(p.revision(), twin.revision());
    }
}
