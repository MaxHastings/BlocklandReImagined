//! Host views: what the host hands a script about one player, bot, brick,
//! entity, object, drop or mini-game, read like a map (`p.name`,
//! `"team" in p`, `p.keys()`).
//!
//! Rhai holds every script value to a size limit counted over everything
//! inside it: an array of maps counts all their entries and all their text
//! together. A list of the build's spawn bricks, the players with their
//! tools, or a team's members gathered by a script grew with the build and
//! the server, and past a few dozen of them the call threw (Slayer's spawn
//! picker, its team lists). A view is the host's value, not the script's:
//! Rhai does not count inside it, so what the host lists never meets a
//! script's own limits however big the build or the server. Each call
//! instead makes at most [`MAX_VIEWS`] distinct views (the same player or
//! brick asked again is the same view) and may write at most
//! [`MAX_VIEW_WRITES`] bytes into views. Expanding them into ordinary values also has a shared
//! native chain budget; retaining the views inside a script stays cheap.
use super::{Fallible, Invocation, fail, with};
use rhai::{Array, Dynamic, Engine, ImmutableString, Map};
use std::sync::Arc;

/// Most distinct views one call makes.
pub const MAX_VIEWS: usize = 16_384;
/// Most bytes one call writes into views (a field set on a view, and the
/// copy a view shared with another value takes before its first change).
pub const MAX_VIEW_WRITES: usize = 1 << 20;

/// One thing in the world, as a script reads it.
#[derive(Clone)]
pub struct View(Arc<Map>);

/// What a view is of, with its id, so the same one asked twice in a call
/// is the same view.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Of {
    Player(u64),
    Connection(u64),
    Brick(u64),
    Entity(u64),
    Drop(u64),
    Minigame(u64),
}

/// The view of `of` (or an uncached one, for `None`), built by `build` the
/// first time this call asks for it. `build` gives a map.
pub(super) fn view_in(
    i: &mut Invocation,
    of: Option<Of>,
    build: impl FnOnce() -> Dynamic,
) -> Fallible<Dynamic> {
    if let Some(of) = of
        && let Some(v) = i.views.get(&of)
    {
        return Ok(Dynamic::from(v.clone()));
    }
    if i.views_made >= MAX_VIEWS {
        return fail(format!(
            "a call reads at most {MAX_VIEWS} players, bricks and other things"
        ));
    }
    i.views_made += 1;
    let map = build().try_cast::<Map>().unwrap_or_default();
    let v = View(Arc::new(map));
    if let Some(of) = of {
        i.views.insert(of, v.clone());
    }
    Ok(Dynamic::from(v))
}

/// Separate native work allowance, shared by all calls into another Add-On.
/// One tick's existing maximum script work gives room for a full real host
/// query (4096 bricks), without silently multiplying arbitrary aliases. The
/// VM still has its own per-hook instruction allowance. The scheduler sees
/// both as work done. Charge one per value/key and one per Dynamic-sized
/// chunk of text before materializing the expanded value.
const MAX_NATIVE_WORK: usize = super::Budget::Tick.operations() as usize;
const MAX_VALUE_DEPTH: usize = 64;
const NATIVE_LIMIT: &str = "expanded host value (native work budget)";
thread_local! {
    static NATIVE_LEFT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}
pub(super) struct NativeBudget(Option<usize>);
impl NativeBudget {
    pub(super) fn begin() -> Self {
        Self(NATIVE_LEFT.with(|n| n.replace(Some(MAX_NATIVE_WORK))))
    }
    pub(super) fn spent(&self) -> u64 {
        NATIVE_LEFT.with(|n| MAX_NATIVE_WORK - n.get().unwrap_or(MAX_NATIVE_WORK)) as u64
    }
}
impl Drop for NativeBudget {
    fn drop(&mut self) {
        NATIVE_LEFT.with(|n| n.set(self.0));
    }
}
fn native_error() -> Box<rhai::EvalAltResult> {
    Box::new(rhai::EvalAltResult::ErrorDataTooLarge(
        NATIVE_LIMIT.into(),
        rhai::Position::NONE,
    ))
}
pub(super) fn is_native_error(error: &rhai::EvalAltResult) -> bool {
    matches!(error, rhai::EvalAltResult::ErrorDataTooLarge(kind, _) if kind == NATIVE_LIMIT)
}
fn with_budget<T>(f: impl FnOnce(&mut usize) -> Fallible<T>) -> Fallible<T> {
    NATIVE_LEFT.with(|cell| {
        let active = cell.get();
        let mut left = active.unwrap_or(MAX_NATIVE_WORK);
        let result = f(&mut left);
        if active.is_some() {
            cell.set(Some(left));
        }
        result
    })
}
fn native_charge(left: &mut usize, units: usize) -> Fallible<()> {
    match left.checked_sub(units) {
        Some(rest) => {
            *left = rest;
            Ok(())
        }
        None => {
            *left = 0;
            Err(native_error())
        }
    }
}
fn bytes_charge(left: &mut Option<usize>, bytes: usize) -> Fallible<()> {
    if let Some(left) = left {
        *left = left.checked_sub(bytes).ok_or_else(|| {
            Box::<rhai::EvalAltResult>::from(format!("a call changes at most {MAX_VIEW_WRITES} bytes of what it reads; copy what it keeps into its own map"))
        })?;
    }
    Ok(())
}
fn text_work(bytes: usize) -> usize {
    bytes.div_ceil(std::mem::size_of::<Dynamic>())
}
fn measure_key(key: &str, native: &mut usize, writes: &mut Option<usize>) -> Fallible<()> {
    native_charge(native, 1 + text_work(key.len()))?;
    bytes_charge(writes, key.len())
}
// Traverse shared views as they will actually expand, not as one Arc pointer.
// Also bounds mutation copy accounting itself before the old map is cloned.
fn measure(
    value: &Dynamic,
    depth: usize,
    native: &mut usize,
    writes: &mut Option<usize>,
) -> Fallible<()> {
    native_charge(native, 1)?;
    if depth > MAX_VALUE_DEPTH {
        return Err(native_error());
    }
    bytes_charge(writes, 16)?;
    if let Some(s) = value.read_lock::<ImmutableString>() {
        native_charge(native, text_work(s.len()))?;
        bytes_charge(writes, s.len())?;
    } else if let Some(a) = value.read_lock::<Array>() {
        for x in a.iter() {
            measure(x, depth + 1, native, writes)?;
        }
    } else if let Some(m) = value.read_lock::<Map>() {
        measure_map(&m, depth, native, writes)?;
    } else if let Some(v) = value.read_lock::<View>() {
        measure_map(&v.0, depth, native, writes)?;
    }
    Ok(())
}
fn measure_map(
    map: &Map,
    depth: usize,
    native: &mut usize,
    writes: &mut Option<usize>,
) -> Fallible<()> {
    for (key, value) in map {
        measure_key(key.as_str(), native, writes)?;
        measure(value, depth + 1, native, writes)?;
    }
    Ok(())
}

impl View {
    /// The view's own map to change, charged for the added value and the
    /// copy of the map if shared. Refuse before doing either allocation.
    fn make_mut(&mut self, adding: Option<(&str, &Dynamic)>) -> Fallible<&mut Map> {
        let before = with(|i| Ok(MAX_VIEW_WRITES.saturating_sub(i.view_writes)))?;
        let mut writes = Some(before);
        with_budget(|native| {
            if let Some((key, value)) = adding {
                measure_key(key, native, &mut writes)?;
                measure(value, 0, native, &mut writes)?;
            }
            if Arc::strong_count(&self.0) > 1 {
                measure_map(&self.0, 0, native, &mut writes)?;
            }
            Ok(())
        })?;
        with(|i| {
            i.view_writes += before - writes.expect("write accounting enabled");
            Ok(())
        })?;
        Ok(Arc::make_mut(&mut self.0))
    }
    fn map(&self) -> Dynamic {
        Dynamic::from_map(self.0.as_ref().clone())
    }
}

/// `value` with each view in it turned back into a plain map, for what
/// leaves the script (state, operations, a hook's answer).
pub fn plain(value: &Dynamic) -> Fallible<Dynamic> {
    with_budget(|native| measure(value, 0, native, &mut None))?;
    Ok(plain_measured(value))
}
fn plain_measured(value: &Dynamic) -> Dynamic {
    if let Some(v) = value.read_lock::<View>() {
        return Dynamic::from_map(
            v.0.iter()
                .map(|(k, x)| (k.clone(), plain_measured(x)))
                .collect(),
        );
    }
    if let Some(a) = value.read_lock::<Array>() {
        return Dynamic::from_array(a.iter().map(plain_measured).collect());
    }
    if let Some(m) = value.read_lock::<Map>() {
        return Dynamic::from_map(
            m.iter()
                .map(|(k, x)| (k.clone(), plain_measured(x)))
                .collect(),
        );
    }
    value.clone()
}

/// Two views are the same thing when they share a map, or name the same
/// id with the same fields.
fn same(a: &View, b: &View) -> bool {
    if Arc::ptr_eq(&a.0, &b.0) {
        return true;
    }
    let id = |v: &View| v.0.get("id").and_then(|i| i.as_int().ok());
    id(a).is_some()
        && id(a) == id(b)
        && a.0.len() == b.0.len()
        && a.0.keys().zip(b.0.keys()).all(|(x, y)| x == y)
}

pub(super) fn register(engine: &mut Engine) {
    // `type_of(p)` is "map", as before views.
    engine.register_type_with_name::<View>("map");
    // `p.name` and `p["name"]` (a property a view lacks is `()`, as a
    // map's is), and `p.name = ...` on the script's own copy.
    engine.register_indexer_get(|v: &mut View, key: &str| {
        v.0.get(key).cloned().unwrap_or(Dynamic::UNIT)
    });
    engine.register_indexer_set(|v: &mut View, key: &str, value: Dynamic| -> Fallible<()> {
        v.make_mut(Some((key, &value)))?.insert(key.into(), value);
        Ok(())
    });
    engine.register_fn("contains", |v: &mut View, key: &str| v.0.contains_key(key));
    engine.register_fn("keys", |v: &mut View| {
        v.0.keys()
            .map(|k| Dynamic::from(ImmutableString::from(k.as_str())))
            .collect::<Array>()
    });
    engine.register_fn("values", |v: &mut View| {
        v.0.values().cloned().collect::<Array>()
    });
    engine.register_fn("len", |v: &mut View| v.0.len() as i64);
    engine.register_fn("is_empty", |v: &mut View| v.0.is_empty());
    engine.register_fn("remove", |v: &mut View, key: &str| -> Fallible<Dynamic> {
        Ok(v.make_mut(None)?.remove(key).unwrap_or(Dynamic::UNIT))
    });
    // The script's own map of it, counted against its limits like any.
    engine.register_fn("to_map", |v: &mut View| v.map());
    engine.register_fn("+", |a: View, b: Map| {
        let mut m = a.0.as_ref().clone();
        m.extend(b);
        m
    });
    engine.register_fn("+", |a: Map, b: View| {
        let mut m = a;
        m.extend(b.0.as_ref().clone());
        m
    });
    engine.register_fn("==", |a: View, b: View| same(&a, &b));
    engine.register_fn("!=", |a: View, b: View| !same(&a, &b));
    engine.register_fn("to_string", |v: &mut View| v.map().to_string());
    engine.register_fn("to_debug", |v: &mut View| format!("{:?}", v.map()));
    let mut iter = rhai::Module::new();
    iter.set_iter(std::any::TypeId::of::<View>(), |v: Dynamic| {
        let keys: Vec<Dynamic> = v
            .try_cast::<View>()
            .map(|v| {
                v.0.keys()
                    .map(|k| Dynamic::from(ImmutableString::from(k.as_str())))
                    .collect()
            })
            .unwrap_or_default();
        Box::new(keys.into_iter())
    });
    engine.register_global_module(iter.into());
}
