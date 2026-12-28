//! Events Add-Ons send each other (`emit`, `listens`): an economy's
//! `paid`, an inventory's `moved`. The engine only carries them; what one
//! means is the sender's and the listener's.
use super::*;

/// Most events waiting for the next tick; more are dropped and the sender
/// is told, so a runaway sender cannot grow the queue.
const MAX_PENDING: usize = 1024;
/// Most callbacks delivered in one tick. An event a listener sends while
/// hearing one waits for the next tick, so a chain of events moves one hop
/// a tick and never loops within one.
const MAX_A_TICK: usize = 256;

#[derive(Default)]
pub(super) struct AddOnEvents {
    pending: VecDeque<Pending>,
    /// Events temporarily detached for dispatch still occupy queue slots.
    in_flight: usize,
}
struct Pending {
    from: String,
    event: script::Emitted,
    /// Initialized once per event; each recipient is removed as it is
    /// delivered, so deferred work never replays an already heard event.
    recipients: Option<Vec<String>>,
}
impl AddOnEvents {
    /// Queue `event` from `package` for the next tick. False when the queue
    /// is full and it was dropped.
    pub(super) fn send(&mut self, package: &str, event: script::Emitted) -> bool {
        if self.pending.len() + self.in_flight >= MAX_PENDING {
            return false;
        }
        self.pending.push_back(Pending {
            from: package.to_owned(),
            event,
            recipients: None,
        });
        true
    }
}

/// Whether a `listens` entry hears `name` from `from`.
fn hears(listen: &str, from: &str, name: &str) -> bool {
    listen
        .split_once(':')
        .is_some_and(|(ns, event)| ns == from && (event == "*" || event == name))
}

impl Session {
    /// Deliver the events sent since the last tick to every Add-On that
    /// listens for them, in the order they were sent.
    pub(in crate::session) fn deliver_addon_events(&mut self) {
        let Some(host) = self.packages.as_mut() else {
            return;
        };
        if host.addon_events.pending.is_empty() {
            return;
        }
        let tick = self.simulation.state().tick;
        let take = host.addon_events.pending.len().min(MAX_A_TICK);
        let mut due: VecDeque<Pending> = host.addon_events.pending.drain(..take).collect();
        host.addon_events.in_flight += due.len();
        let listeners: Vec<(String, Vec<String>)> = host
            .catalog
            .behaviours()
            .filter(|(_, b)| !b.listens.is_empty())
            .map(|(id, b)| (id.clone(), b.listens.clone()))
            .collect();
        let mut blocked = BTreeSet::new();
        let mut delivered = 0;
        let mut deferred = VecDeque::new();
        while let Some(mut pending) = due.pop_front() {
            let recipients = pending.recipients.take().unwrap_or_else(|| {
                listeners
                    .iter()
                    .filter(|(_, listens)| {
                        listens
                            .iter()
                            .any(|l| hears(l, &pending.from, &pending.event.name))
                    })
                    .map(|(package, _)| package.clone())
                    .collect()
            });
            let data = rhai_value(&pending.event.data);
            let mut remaining = Vec::new();
            for package in recipients {
                let Some(host) = self.packages.as_mut() else {
                    return;
                };
                if delivered >= MAX_A_TICK
                    || blocked.contains(&package)
                    || host.shares.work.available(&package, tick) <= 0
                {
                    // Do not let a later event overtake this one for the
                    // same listener. Other listeners can still make progress.
                    blocked.insert(package.clone());
                    remaining.push(package);
                    continue;
                }
                let _ = self.run_package(
                    &package,
                    "on_addon_event",
                    vec![
                        Dynamic::from(pending.from.clone()),
                        Dynamic::from(pending.event.name.clone()),
                        data.clone(),
                    ],
                    Budget::Command,
                    None,
                    None,
                    None,
                );
                self.charge_work(&package);
                delivered += 1;
            }
            if remaining.is_empty() {
                if let Some(host) = self.packages.as_mut() {
                    host.addon_events.in_flight -= 1;
                }
            } else {
                pending.recipients = Some(remaining);
                deferred.push_back(pending);
            }
            if delivered >= MAX_A_TICK {
                deferred.append(&mut due);
                break;
            }
        }
        if let Some(host) = self.packages.as_mut() {
            host.addon_events.in_flight -= deferred.len();
            // Deferred original events stay ahead of any emitted by this
            // tick's callbacks. No callback-created event is delivered now.
            deferred.append(&mut host.addon_events.pending);
            host.addon_events.pending = deferred;
        }
    }
}

fn rhai_value(value: &serde_json::Value) -> Dynamic {
    bri_package_runtime::rhai::serde::to_dynamic(value).unwrap_or(Dynamic::UNIT)
}

#[cfg(test)]
mod tests {
    use super::hears;

    #[test]
    fn a_listen_hears_its_event_or_every_event_of_its_add_on() {
        assert!(hears("economy:paid", "economy", "paid"));
        assert!(hears("economy:*", "economy", "paid"));
        assert!(!hears("economy:paid", "economy", "charged"));
        assert!(!hears("economy:*", "bank", "paid"));
    }
}
