//! A host's crash-recovery snapshot: one file per hosted world, in the
//! host's own state folder (never a folder of saves the player browses),
//! replaced in place while the world changes and deleted when the host
//! stops cleanly. A file that is still there when the next game starts
//! means the last one ended abnormally (a crash, a host fault, a killed
//! server), and only then is it offered back.
//!
//! v20 never saved on its own, and a timer that kept adding save files was
//! removed for filling the save folder (`df90261`): this is one hidden slot,
//! not a save history.
use anyhow::Result;
use bri_sim::session::Session;
use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

/// Where a host keeps its recovery snapshot, and how often it looks.
#[derive(Debug, Clone)]
pub struct Recovery {
    pub path: PathBuf,
    pub every: Duration,
}
impl Recovery {
    /// A crash loses at most about this much building. Writing happens off
    /// the host's tick and only when something changed.
    pub const EVERY: Duration = Duration::from_secs(60);
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            every: Self::EVERY,
        }
    }
}

/// The world and mini-game a snapshot holds (`Session::recovery_snapshot`).
pub type Snapshot = (bri_world::World, Option<serde_json::Value>);

/// Write `snapshot` to `path` as a build (with events, ownership and its
/// mini-game), replacing what was there in one atomic step.
pub fn write(path: &Path, snapshot: Snapshot) -> Result<()> {
    let (world, minigame) = snapshot;
    let mut build = bri_world::build::SavedBuild::capture(&world, true, true)?;
    build.minigame = minigame;
    // Encoding validates the final snapshot, including its mini-game.
    bri_files::replace(path, &bri_world::build::encode(&build)?)?;
    Ok(())
}

/// What a snapshot is compared by: the world's revision and the mini-game.
type Fingerprint = (u64, Option<serde_json::Value>);

/// When to take a snapshot. The clock is passed in, so tests drive it.
pub(crate) struct Schedule {
    every: Duration,
    next: Instant,
    /// What the slot (or, before the first write, the starting world) holds.
    kept: Fingerprint,
}
impl Schedule {
    pub(crate) fn new(every: Duration, now: Instant, start: &Snapshot) -> Self {
        Self {
            every,
            next: now + every,
            kept: (start.0.revision, start.1.clone()),
        }
    }
    /// Whether to look at the world now. Cheap: called every tick.
    pub(crate) fn due(&self, now: Instant) -> bool {
        now >= self.next
    }
    /// After a look at `now`: the snapshot to write, when it differs from
    /// what is kept.
    pub(crate) fn take(&mut self, now: Instant, snapshot: Snapshot) -> Option<Snapshot> {
        self.next = now + self.every;
        let fingerprint = (snapshot.0.revision, snapshot.1.clone());
        (fingerprint != self.kept).then_some(snapshot)
    }
    fn written(&mut self, fingerprint: Fingerprint) {
        self.kept = fingerprint;
    }
}

/// A staging file this old belongs to a writer that is gone: a snapshot
/// takes seconds to write.
const STALE_STAGING: Duration = Duration::from_secs(600);

/// A running host's recovery slot.
pub(crate) struct Keeper {
    path: PathBuf,
    schedule: Schedule,
    writing: Option<tokio::task::JoinHandle<Result<Fingerprint>>>,
    retain_until_saved: bool,
}
impl Keeper {
    pub(crate) fn new(recovery: Recovery, session: &Session, retain_until_saved: bool) -> Self {
        // A writer killed mid-snapshot leaves its staging file behind.
        bri_files::sweep_stale(&recovery.path, STALE_STAGING);
        Self {
            schedule: Schedule::new(recovery.every, Instant::now(), &session.recovery_snapshot()),
            path: recovery.path,
            writing: None,
            retain_until_saved,
        }
    }
    /// Called each tick: on schedule, hands a changed snapshot to a
    /// blocking thread to encode and write. Taking it copies no brick.
    pub(crate) fn tick(&mut self, now: Instant, session: &Session) {
        if !self.schedule.due(now) {
            return;
        }
        if let Some(writing) = &mut self.writing {
            // Never mark a snapshot as kept until its atomic write succeeds.
            // If the disk was temporarily unavailable, the same revision
            // will be eligible again at the next scheduled look.
            if !writing.is_finished() {
                return;
            }
            match Pin::new(writing).poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Pending => return,
                Poll::Ready(Ok(Ok(fingerprint))) => self.schedule.written(fingerprint),
                Poll::Ready(Ok(Err(error))) => {
                    eprintln!("Could not keep the recovery snapshot: {error:#}")
                }
                Poll::Ready(Err(error)) => eprintln!("Recovery writer stopped: {error:#}"),
            }
            self.writing = None;
        }
        if let Some(snapshot) = self.schedule.take(now, session.recovery_snapshot()) {
            let path = self.path.clone();
            let fingerprint = (snapshot.0.revision, snapshot.1.clone());
            self.writing = Some(tokio::task::spawn_blocking(move || {
                write(&path, snapshot)?;
                Ok(fingerprint)
            }));
        }
    }
    /// The host stopped. Cleanly: the slot is deleted (nothing to
    /// recover). After a failure: the final world is written to it, and its
    /// path returned.
    pub(crate) fn finish(
        self,
        failed: bool,
        session: &Session,
    ) -> impl std::future::Future<Output = Option<PathBuf>> + Send + use<> {
        // A session a panic left half-changed may panic again; the last
        // scheduled snapshot then stays.
        let last = failed.then(|| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.recovery_snapshot()))
        });
        self.finish_with(last)
    }
    async fn finish_with(mut self, last: Option<std::thread::Result<Snapshot>>) -> Option<PathBuf> {
        if let Some(writing) = self.writing.take() {
            match writing.await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => eprintln!("Could not keep the recovery snapshot: {error:#}"),
                Err(error) => eprintln!("Recovery writer stopped: {error:#}"),
            }
        }
        let Some(last) = last else {
            if self.retain_until_saved {
                // Dedicated hosts save the final World from ServerReport
                // after the session stops. Only the caller can retire the
                // periodic slot once that durable commit succeeds.
                return self.path.is_file().then_some(self.path);
            }
            match std::fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => eprintln!(
                    "Could not remove the recovery snapshot {}: {error}",
                    self.path.display()
                ),
            }
            return None;
        };
        let path = self.path.clone();
        let written = match last {
            Ok(snapshot) => tokio::task::spawn_blocking(move || write(&path, snapshot))
                .await
                .map_err(anyhow::Error::from)
                .and_then(|r| r),
            Err(_) => Err(anyhow::anyhow!("the world could not be read")),
        };
        match written {
            Ok(()) => Some(self.path),
            Err(error) => {
                eprintln!("Could not keep the final world for recovery: {error:#}");
                self.path.is_file().then_some(self.path)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world(revision: u64) -> bri_world::World {
        let mut world = bri_world::World::new("w".into(), "map".into(), vec![[1.0; 4]]);
        world.revision = revision;
        world
    }
    #[tokio::test]
    async fn dedicated_recovery_survives_a_clean_stop_until_final_save() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("slot.json");
        std::fs::write(&path, b"kept snapshot")?;
        let keeper = |retain_until_saved| Keeper {
            path: path.clone(),
            schedule: Schedule::new(Duration::from_secs(60), Instant::now(), &(world(1), None)),
            writing: None,
            retain_until_saved,
        };
        assert_eq!(
            keeper(true).finish_with(None).await.as_deref(),
            Some(path.as_path())
        );
        assert_eq!(std::fs::read(&path)?, b"kept snapshot");
        assert!(keeper(false).finish_with(None).await.is_none());
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn a_snapshot_is_taken_on_schedule_and_only_when_the_world_changed() {
        let start = Instant::now();
        let every = Duration::from_secs(60);
        let mut schedule = Schedule::new(every, start, &(world(5), None));
        assert!(!schedule.due(start + Duration::from_secs(59)));
        let at = start + every;
        assert!(schedule.due(at));
        // Nobody built: nothing is written, and the next look is a full
        // interval later.
        assert!(schedule.take(at, (world(5), None)).is_none());
        assert!(!schedule.due(at + Duration::from_secs(30)));
        let at = at + every;
        assert!(schedule.take(at, (world(6), None)).is_some());
        // A failed write never updates the kept revision. The same world
        // can be retried even though nobody happened to build again.
        let at = at + every;
        assert!(schedule.take(at, (world(6), None)).is_some());
        schedule.written((6, None));
        // After success the same world writes nothing.
        let at = at + every;
        assert!(schedule.take(at, (world(6), None)).is_none());
        // A mini-game change alone (teams, settings) is kept too.
        let at = at + every;
        let game = Some(serde_json::json!({"teams":[{"name":"Red"}]}));
        assert!(schedule.take(at, (world(6), game.clone())).is_some());
        schedule.written((6, game.clone()));
        assert!(schedule.take(at + every, (world(6), game)).is_none());
    }
}
