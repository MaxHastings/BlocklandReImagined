//! Where a host keeps what Add-Ons' rules save between games and restarts
//! (`set_host_data`): a roleplay server's money and ranks, Slayer's saved
//! configs. One small JSON file per Add-On in a folder of the host's own
//! (`<state>/addon-data/<add-on>.json`); rules never see a path, and each
//! Add-On reaches only its own file through the engine's keys and limits
//! (64 keys, 256 KiB a value).
//!
//! Saving happens off the game's thread: the newest data of each Add-On
//! waits for a writer thread, which replaces the file whole (written beside
//! it, then renamed over it), so a crash leaves the last complete save.
use bri_sim::session::AddOnData;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Data = BTreeMap<String, serde_json::Value>;

#[derive(Default)]
struct Queue {
    /// The newest data of each Add-On not yet on disk.
    waiting: BTreeMap<String, Arc<Data>>,
    /// The writer is writing this Add-On's data now.
    writing: Option<(String, Arc<Data>)>,
    /// Failed values stay visible and eligible for another disk attempt.
    retry: BTreeMap<String, (Instant, Arc<Data>)>,
    flushing: usize,
    closed: bool,
}

struct Shared {
    dir: PathBuf,
    queue: Mutex<Queue>,
    wake: Condvar,
    retry_every: Duration,
}

/// Add-On data kept in files under one folder.
pub struct AddOnDataFiles {
    shared: Arc<Shared>,
    writer: Option<std::thread::JoinHandle<()>>,
}

/// The file `package`'s data is kept in, or `None` for an id that is not a
/// plain Add-On id (never a path).
fn file(dir: &Path, package: &str) -> Option<PathBuf> {
    bri_package::id::namespace_problem(package)
        .is_none()
        .then(|| dir.join(format!("{package}.json")))
}

impl AddOnDataFiles {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::with_retry(dir.into(), Duration::from_secs(10))
    }

    fn with_retry(dir: PathBuf, retry_every: Duration) -> Self {
        let shared = Arc::new(Shared {
            dir,
            queue: Mutex::new(Queue::default()),
            wake: Condvar::new(),
            retry_every,
        });
        let worker = shared.clone();
        let writer = std::thread::Builder::new()
            .name("add-on data".into())
            .spawn(move || write_loop(&worker))
            .ok();
        Self { shared, writer }
    }

    /// Attempt all currently pending writes and retry earlier failures once.
    /// A persistent disk failure remains visible in memory and is reported,
    /// but must not block host shutdown indefinitely.
    pub fn flush(&self) {
        let mut queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.flushing += 1;
        let retries = std::mem::take(&mut queue.retry);
        for (package, (_, data)) in retries {
            queue.waiting.entry(package).or_insert(data);
        }
        self.shared.wake.notify_all();
        while !queue.waiting.is_empty() || queue.writing.is_some() {
            if self.writer.is_none()
                && queue.writing.is_none()
                && let Some((package, data)) = queue.waiting.pop_first()
            {
                queue.writing = Some((package.clone(), data.clone()));
                drop(queue);
                complete_write(&self.shared, package, data, false);
                queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                continue;
            }
            queue = self
                .shared
                .wake
                .wait(queue)
                .unwrap_or_else(|e| e.into_inner());
        }
        queue.flushing -= 1;
        self.shared.wake.notify_all();
    }
}

impl Drop for AddOnDataFiles {
    fn drop(&mut self) {
        self.flush();
        {
            let mut queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
            queue.closed = true;
            if !queue.retry.is_empty() {
                bri_console::warn(format!(
                    "Could not persist {} Add-On data file(s) before shutdown.",
                    queue.retry.len()
                ));
            }
        }
        self.shared.wake.notify_all();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_loop(shared: &Shared) {
    let mut queue = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if queue.closed {
            return;
        }
        let next = queue
            .waiting
            .pop_first()
            .map(|(package, data)| (package, data, false));
        let next = next.or_else(|| {
            if queue.flushing != 0 {
                return None;
            }
            let now = Instant::now();
            let ready = queue
                .retry
                .iter()
                .find(|(_, (due, _))| *due <= now)
                .map(|(package, _)| package.clone())?;
            let (_, data) = queue.retry.remove(&ready)?;
            Some((ready, data, true))
        });
        if let Some((package, data, retry)) = next {
            queue.writing = Some((package.clone(), data.clone()));
            drop(queue);
            complete_write(shared, package, data, retry);
            queue = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
            continue;
        }
        let next_due = (queue.flushing == 0)
            .then(|| queue.retry.values().map(|(due, _)| *due).min())
            .flatten();
        queue = match next_due {
            Some(due) => {
                shared
                    .wake
                    .wait_timeout(queue, due.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            }
            None => shared.wake.wait(queue).unwrap_or_else(|e| e.into_inner()),
        };
    }
}

fn complete_write(shared: &Shared, package: String, data: Arc<Data>, retry: bool) {
    let result = write(&shared.dir, &package, &data);
    if let Err(error) = &result
        && !retry
    {
        bri_console::warn(format!(
            "Could not save {package}'s Add-On data: {error:#}; will retry."
        ));
    }
    let mut queue = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
    // A newer queued value supersedes this failed write; never replay an
    // older value over it or make a disk failure look like a deletion.
    if result.is_err() && !queue.waiting.contains_key(&package) {
        queue
            .retry
            .insert(package, (Instant::now() + shared.retry_every, data));
    }
    queue.writing = None;
    shared.wake.notify_all();
}

fn write(dir: &Path, package: &str, data: &Data) -> anyhow::Result<()> {
    let path = file(dir, package).ok_or_else(|| anyhow::anyhow!("Invalid Add-On id"))?;
    std::fs::create_dir_all(dir)?;
    if data.is_empty() {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(()),
        }
    }
    bri_files::replace(&path, &serde_json::to_vec_pretty(data)?)?;
    Ok(())
}

impl AddOnData for AddOnDataFiles {
    fn load(&self, package: &str) -> Data {
        {
            let queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(data) = queue.waiting.get(package) {
                return data.as_ref().clone();
            }
            if let Some((_, data)) = queue.writing.as_ref().filter(|(p, _)| p == package) {
                return data.as_ref().clone();
            }
            if let Some((_, data)) = queue.retry.get(package) {
                return data.as_ref().clone();
            }
        }
        let Some(path) = file(&self.shared.dir, package) else {
            return Data::new();
        };
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                bri_console::warn(format!(
                    "{} is damaged and was not read: {error}",
                    path.display()
                ));
                Data::new()
            }),
            Err(_) => Data::new(),
        }
    }

    fn save(&self, package: &str, data: &Data) {
        if file(&self.shared.dir, package).is_none() {
            return;
        }
        let mut queue = self.shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.retry.remove(package);
        queue
            .waiting
            .insert(package.to_owned(), Arc::new(data.clone()));
        drop(queue);
        self.shared.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_an_add_on_saves_is_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        {
            let files = AddOnDataFiles::new(dir.path());
            let data = Data::from([("money".into(), json!({ "1234": 250 }))]);
            files.save("roleplay", &data);
            // Read back before it reaches the disk.
            assert_eq!(files.load("roleplay"), data);
        }
        let again = AddOnDataFiles::new(dir.path());
        assert_eq!(again.load("roleplay")["money"], json!({ "1234": 250 }));
        assert!(again.load("economy").is_empty());
    }

    #[test]
    fn failed_add_on_data_is_still_visible_and_persists_after_the_disk_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, b"file, not a directory").unwrap();
        let files = AddOnDataFiles::with_retry(blocked.clone(), Duration::from_millis(20));
        let data = Data::from([("money".into(), json!(250))]);
        files.save("roleplay", &data);
        files.flush();
        assert_eq!(files.load("roleplay"), data);
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        let path = blocked.join("roleplay.json");
        let until = Instant::now() + Duration::from_secs(2);
        while !path.exists() {
            assert!(
                Instant::now() < until,
                "unchanged failed value never retried"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        files.flush();
        let newer = Data::from([("money".into(), json!(251))]);
        files.save("roleplay", &newer);
        files.flush();
        assert_eq!(
            serde_json::from_slice::<Data>(&std::fs::read(&path).unwrap()).unwrap(),
            newer
        );
    }

    #[test]
    fn a_newer_value_supersedes_a_failed_write_before_the_disk_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, b"not a directory").unwrap();
        let files = AddOnDataFiles::with_retry(blocked.clone(), Duration::from_secs(60));
        files.save("roleplay", &Data::from([("money".into(), json!(250))]));
        files.flush();
        let newer = Data::from([("money".into(), json!(251))]);
        files.save("roleplay", &newer);
        files.flush();
        assert_eq!(files.load("roleplay"), newer);
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        files.flush();
        let bytes = std::fs::read(blocked.join("roleplay.json")).unwrap();
        assert_eq!(serde_json::from_slice::<Data>(&bytes).unwrap(), newer);
    }

    #[test]
    fn an_id_that_is_not_an_add_on_id_reaches_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let files = AddOnDataFiles::new(dir.path().join("data"));
        files.save("../escape", &Data::from([("k".into(), json!(1))]));
        files.flush();
        assert!(!dir.path().join("escape.json").exists());
        assert!(files.load("../escape").is_empty());
    }

    #[test]
    fn forgetting_everything_removes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let files = AddOnDataFiles::new(dir.path());
        files.save("ranks", &Data::from([("k".into(), json!(1))]));
        files.flush();
        assert!(dir.path().join("ranks.json").exists());
        files.save("ranks", &Data::new());
        files.flush();
        assert!(!dir.path().join("ranks.json").exists());
    }
}
