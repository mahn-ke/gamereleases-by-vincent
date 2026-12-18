// AbortController/AbortSignal for the popularity refresh: a flag plus a wake-up for waiters

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

#[derive(Clone, Default)]
pub struct Cancel(Arc<(AtomicBool, Notify)>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }

    pub fn cancel(&self) {
        self.0.0.store(true, Ordering::SeqCst);
        self.0.1.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.0.load(Ordering::SeqCst)
    }

    /// Resolves once cancelled
    pub async fn cancelled(&self) {
        loop {
            let notified = self.0.1.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

/// The AbortSignal fired
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aborted;

/// Runs `future` unless `cancel` fires first
pub async fn or_cancel<T>(cancel: Option<&Cancel>, future: impl Future<Output = T>) -> Result<T, Aborted> {
    match cancel {
        None => Ok(future.await),
        Some(c) => {
            if c.is_cancelled() {
                return Err(Aborted);
            }
            tokio::select! {
                value = future => Ok(value),
                _ = c.cancelled() => Err(Aborted),
            }
        }
    }
}
