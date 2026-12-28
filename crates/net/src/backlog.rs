//! The brick changes a host keeps after broadcasting them, so a player
//! whose connection dropped can resume with the bricks they still hold and
//! receive only what changed since ([`crate::protocol::Hello::kept`])
//! instead of the whole world.
use bri_world::{Brick, BrickId};
use std::collections::{BTreeMap, VecDeque};

/// Most changed bricks the backlog holds; older updates are forgotten
/// first, and a resume from before them downloads the whole world.
pub const MOST_BRICKS: usize = 20_000;
/// Most updates the backlog holds (at 20 updates a second, a few minutes
/// of a busy build).
pub const MOST_UPDATES: usize = 4096;
/// Retained versions may contain large event/string payloads. Charge the
/// shared brick storage bound, not just count, within one decoded frame's
/// existing memory budget; an older resume simply gets a full world.
pub const MOST_BYTES: u64 = crate::codec::MAX_DECODED as u64;

/// Recent updates' brick changes by the cursor each update moved to.
#[derive(Debug)]
struct RetainedUpdate {
    cursor: u64,
    changes: BTreeMap<BrickId, Option<Brick>>,
    bytes: u64,
}

#[derive(Debug)]
pub struct Backlog {
    /// Changes since any cursor at or after this are all here.
    floor: u64,
    updates: VecDeque<RetainedUpdate>,
    bricks: usize,
    bytes: u64,
}
impl Backlog {
    /// An empty backlog current to `cursor`.
    pub fn new(cursor: u64) -> Self {
        Self {
            floor: cursor,
            updates: VecDeque::new(),
            bricks: 0,
            bytes: 0,
        }
    }
    /// The world was replaced (a map change at `cursor`): nothing held
    /// before applies, and a client current to `cursor` itself may hold
    /// the old world, so only cursors after it can resume over their
    /// bricks.
    pub fn reset(&mut self, cursor: u64) {
        self.updates.clear();
        self.bricks = 0;
        self.bytes = 0;
        self.floor = cursor.saturating_add(1);
    }
    /// Keep an update's changes; `cursor` is the one it moved clients to.
    pub fn record(&mut self, cursor: u64, bricks: &BTreeMap<BrickId, Option<Brick>>) {
        if bricks.is_empty() {
            return;
        }
        let bytes = if bricks.len() > MOST_BRICKS {
            None
        } else {
            bricks.values().try_fold(0u64, |total, brick| {
                let bytes = total.checked_add(brick.as_ref().map_or(32, Brick::stored_bound))?;
                (bytes <= MOST_BYTES).then_some(bytes)
            })
        };
        let Some(bytes) = bytes else {
            // One update bigger than the whole backlog (a build loaded):
            // nothing before it can be resumed over either.
            self.updates.clear();
            self.bricks = 0;
            self.bytes = 0;
            self.floor = cursor;
            return;
        };
        // Evict first: an admissible new update need not temporarily
        // coexist with all the older retained payloads.
        while self.bricks + bricks.len() > MOST_BRICKS
            || self.updates.len() >= MOST_UPDATES
            || self.bytes + bytes > MOST_BYTES
        {
            let Some(forgotten) = self.updates.pop_front() else {
                break;
            };
            self.bricks -= forgotten.changes.len();
            self.bytes -= forgotten.bytes;
            self.floor = forgotten.cursor;
        }
        self.updates.push_back(RetainedUpdate {
            cursor,
            changes: bricks.clone(),
            bytes,
        });
        self.bricks += bricks.len();
        self.bytes += bytes;
    }
    /// Every brick changed after `cursor` up to `now` (the host's current
    /// cursor), latest change per brick, or `None` when the backlog no
    /// longer reaches back that far or `cursor` is not one the host moved
    /// clients to.
    pub fn changes_since(&self, cursor: u64, now: u64) -> Option<BTreeMap<BrickId, Option<Brick>>> {
        if cursor < self.floor || cursor > now {
            return None;
        }
        let mut changes = BTreeMap::new();
        for update in &self.updates {
            if update.cursor > cursor {
                changes.extend(update.changes.iter().map(|(id, b)| (*id, b.clone())));
            }
        }
        Some(changes)
    }
    pub fn len(&self) -> usize {
        self.bricks
    }
    pub fn is_empty(&self) -> bool {
        self.bricks == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bri_world::ContentRef;
    fn brick(id: u64) -> Brick {
        Brick::new(
            ContentRef::Resolved("plate".into()),
            [id as f32, 0.1, 0.0],
            1,
        )
    }
    fn update(ids: impl IntoIterator<Item = (u64, bool)>) -> BTreeMap<BrickId, Option<Brick>> {
        ids.into_iter()
            .map(|(id, present)| (id, present.then(|| brick(id))))
            .collect()
    }
    #[test]
    fn changes_since_a_cursor_merge_later_updates_latest_wins() {
        let mut backlog = Backlog::new(10);
        backlog.record(11, &update([(1, true), (2, true)]));
        backlog.record(12, &update([(2, false), (3, true)]));
        backlog.record(13, &update([(3, true)]));
        let since_10 = backlog.changes_since(10, 13).unwrap();
        assert_eq!(since_10.len(), 3);
        assert!(since_10[&1].is_some());
        assert!(since_10[&2].is_none(), "removed after it was planted");
        assert!(since_10[&3].is_some());
        let since_12 = backlog.changes_since(12, 13).unwrap();
        assert_eq!(since_12.keys().copied().collect::<Vec<_>>(), [3]);
        assert!(backlog.changes_since(13, 13).unwrap().is_empty());
        assert!(
            backlog.changes_since(9, 13).is_none(),
            "before the host kept changes"
        );
        assert!(
            backlog.changes_since(14, 13).is_none(),
            "a cursor the host never reached"
        );
    }
    #[test]
    fn forgetting_old_updates_raises_the_floor() {
        let mut backlog = Backlog::new(0);
        let per_update = MOST_BRICKS / 4;
        for i in 1..=5u64 {
            let base = (i - 1) * per_update as u64;
            backlog.record(
                i,
                &update((1..=per_update as u64).map(|k| (base + k, true))),
            );
        }
        assert!(backlog.len() <= MOST_BRICKS);
        assert!(
            backlog.changes_since(0, 5).is_none(),
            "the first update was forgotten"
        );
        assert_eq!(backlog.changes_since(1, 5).unwrap().len(), 4 * per_update);
        backlog.record(6, &update((1..=MOST_BRICKS as u64 + 1).map(|k| (k, true))));
        assert!(
            backlog.is_empty(),
            "an update bigger than the backlog empties it"
        );
        assert!(backlog.changes_since(5, 6).is_none());
        assert!(backlog.changes_since(6, 6).unwrap().is_empty());
    }
    #[test]
    fn large_retained_versions_are_charged_before_cloning() {
        // Use a small fixture budget through accounting injection rather
        // than allocating 128 MB of strings to check byte eviction.
        let mut backlog = Backlog::new(0);
        let first = update([(1, true)]);
        backlog.record(1, &first);
        assert_eq!(backlog.bytes, first[&1].as_ref().unwrap().stored_bound());
        backlog.updates[0].bytes = MOST_BYTES;
        backlog.bytes = MOST_BYTES;
        backlog.record(2, &update([(2, true)]));
        assert!(backlog.changes_since(0, 2).is_none());
        assert_eq!(backlog.changes_since(1, 2).unwrap().len(), 1);
        assert!(backlog.bytes < MOST_BYTES);
        backlog.reset(2);
        assert_eq!(backlog.bytes, 0);
    }
    #[test]
    fn a_map_change_forgets_everything_including_its_own_cursor() {
        let mut backlog = Backlog::new(0);
        backlog.record(1, &update([(1, true)]));
        backlog.reset(1);
        assert!(
            backlog.changes_since(1, 1).is_none(),
            "cursor 1 may hold the old map"
        );
        backlog.record(2, &update([(5, true)]));
        assert_eq!(backlog.changes_since(2, 2).unwrap().len(), 0);
        assert!(backlog.changes_since(1, 2).is_none());
    }
}
