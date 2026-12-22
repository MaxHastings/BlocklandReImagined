//! The journal of changes to fixed collision: one number that moves with
//! every change, and the boxes changed for whoever needs to know where.
use std::collections::VecDeque;

/// A changed box, as (min, max).
pub type ChangedBox = ([f32; 3], [f32; 3]);

/// Entries kept for [`Changes::since`] once the taker has had them.
const KEPT: usize = 4096;

#[derive(Default)]
pub struct Changes {
    version: u64,
    /// Changes after version `floor`, oldest first. None: somewhere unknown.
    log: VecDeque<(u64, Option<ChangedBox>)>,
    floor: u64,
    /// The version [`Self::take`] last reached, while it has a reader.
    taken: Option<u64>,
    /// Someone holds snapshots and may ask `since`.
    watched: bool,
}

impl Changes {
    /// Moves with every change.
    pub fn version(&self) -> u64 {
        self.version
    }
    /// Whether working out where a change was is worth it to anyone.
    pub fn wants_boxes(&self) -> bool {
        self.watched || self.taken.is_some()
    }
    /// From now on keep boxes for [`Self::since`].
    pub fn watch(&mut self) {
        self.watched = true;
    }
    /// Something changed inside `b`.
    pub fn note(&mut self, b: ChangedBox) {
        self.push(Some(b));
    }
    /// Something changed, anywhere.
    pub fn touch(&mut self) {
        self.push(None);
    }
    fn push(&mut self, b: Option<ChangedBox>) {
        self.version += 1;
        self.log.push_back((self.version, b));
        // What the taker has not had yet is never dropped.
        while self.log.len() > KEPT
            && let Some(&(version, _)) = self.log.front()
            && self.taken.is_none_or(|taken| version <= taken)
        {
            self.floor = version;
            self.log.pop_front();
        }
    }
    fn after(&self, version: u64) -> impl Iterator<Item = &Option<ChangedBox>> {
        let start = self.log.partition_point(|&(v, _)| v <= version);
        self.log.range(start..).map(|(_, b)| b)
    }
    /// Boxes changed after `version`, or None when that can't be told: treat
    /// everything as changed.
    pub fn since(&self, version: u64) -> Option<Vec<ChangedBox>> {
        if version < self.floor {
            return None;
        }
        self.after(version).copied().collect()
    }
    /// Start or stop the reader [`Self::take`] serves.
    pub fn track(&mut self, track: bool) {
        match (track, self.taken) {
            (true, None) => self.taken = Some(self.version),
            (false, Some(_)) => self.taken = None,
            _ => {}
        }
    }
    /// Boxes changed since the last take, while tracking.
    pub fn take(&mut self) -> Vec<ChangedBox> {
        let Some(taken) = self.taken else {
            return Vec::new();
        };
        let boxes = self.after(taken).flatten().copied().collect();
        self.taken = Some(self.version);
        boxes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taker_loses_nothing_and_an_old_asker_is_told_so() {
        let mut changes = Changes::default();
        changes.track(true);
        for i in 0..KEPT * 2 {
            let at = i as f32;
            changes.note(([at; 3], [at + 1.0; 3]));
        }
        assert_eq!(changes.take().len(), KEPT * 2);
        changes.note(([0.0; 3], [1.0; 3]));
        assert_eq!(changes.since(0), None, "dropped entries");
        let now = changes.version();
        assert_eq!(changes.since(now), Some(Vec::new()));
        assert_eq!(changes.since(now - 1).map(|b| b.len()), Some(1));
        changes.touch();
        assert_eq!(changes.since(now), None, "somewhere unknown");
        assert!(changes.take().len() == 1 && changes.take().is_empty());
    }
}
