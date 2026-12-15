//! One run per key at a time, the newest winning: a run started for a key stops the one
//! still running or waiting for that key. Used to keep one compile per project, a new
//! compile ending the old one (dropping its future kills its process tree).

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{Mutex as AsyncMutex, watch};

#[derive(Default)]
pub struct Latest {
    slots: Mutex<HashMap<String, Arc<Slot>>>,
}

struct Slot {
    /// Held by the run in progress.
    running: AsyncMutex<()>,
    /// Bumped by every run that starts; a run that sees it change has been superseded.
    started: watch::Sender<u64>,
}

impl Latest {
    /// Runs `work` once the earlier run for `key` has stopped. Resolves `None` (dropping
    /// `work`) when a newer run for `key` starts before `work` ends.
    pub async fn run<T>(&self, key: &str, work: impl Future<Output = T>) -> Option<T> {
        let slot = {
            // A panic while the map was held cannot leave it half-changed: keep using it.
            let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
            slots
                .entry(key.to_owned())
                .or_insert_with(|| {
                    Arc::new(Slot {
                        running: AsyncMutex::new(()),
                        started: watch::channel(0).0,
                    })
                })
                .clone()
        };
        slot.started.send_modify(|n| *n += 1);
        let mut started = slot.started.subscribe();
        tokio::select! {
            biased;
            // The sender lives in `slot`, held here, so `changed` only ends on a new run.
            _ = started.changed() => None,
            out = async {
                let _running = slot.running.lock().await;
                work.await
            } => Some(out),
        }
    }
}
