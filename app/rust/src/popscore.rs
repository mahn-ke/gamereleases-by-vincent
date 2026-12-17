// popscore.js: IGDB popularity (visits + want-to-play) for every cached game. A daily refresh at
// 07:00 Berlin, cold runs for games without a score, manual runs and cancellation from the admin
// page; the job state is persisted in meta.popscore_job like the JS app.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::cancel::Cancel;
use crate::clock::{iso, now_iso, now_ms};
use crate::db::Db;
use crate::igdb::{Igdb, IgdbError};
use crate::timeutil::{daily_refresh_times, timestamp_in_berlin};

const ACTIVE: [&str; 4] = ["fetching_list", "fetching_metrics", "saving_batch", "canceling"];

#[derive(Default)]
struct State {
    job: Value,
    pending_cold: bool,
    pending_daily: Option<String>,
    stopped: bool,
    running: bool,
    cancel: Option<Cancel>,
    done: Option<Arc<tokio::sync::Notify>>,
}

pub struct PopScore {
    db: Arc<Db>,
    igdb: Arc<Igdb>,
    pub batch_size: usize,
    state: Mutex<State>,
}

#[derive(Debug, PartialEq)]
pub enum RefreshResult {
    Unavailable,
    Running,
    Started,
}

impl PopScore {
    pub fn new(db: Arc<Db>, igdb: Arc<Igdb>) -> Arc<PopScore> {
        Self::with_batch_size(db, igdb, 200)
    }

    /// `batchSize` of the JS constructor (games per IGDB popularity request)
    pub fn with_batch_size(db: Arc<Db>, igdb: Arc<Igdb>, batch_size: usize) -> Arc<PopScore> {
        let job = db.get().get_meta("popscore_job").and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        let popscore = Arc::new(PopScore { db, igdb, batch_size, state: Mutex::new(State { job, ..State::default() }) });
        {
            let mut state = popscore.lock();
            let active = state.job.get("state").and_then(Value::as_str).is_some_and(|s| ACTIVE.contains(&s));
            if active {
                popscore.update(&mut state, &[("state", json!("interrupted")), ("endedAt", json!(now_iso()))]);
            }
        }
        popscore
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// this.job = { ...this.job, ...fields }, persisted
    fn update(&self, state: &mut State, fields: &[(&str, Value)]) {
        if !state.job.is_object() {
            state.job = Value::Object(Default::default());
        }
        let job = state.job.as_object_mut().unwrap();
        for (key, value) in fields {
            job.insert(key.to_string(), value.clone());
        }
        self.db.get().set_meta("popscore_job", &state.job.to_string());
    }

    /// { configured, running, job, lastCompleted, nextRefresh }
    pub fn status(&self) -> Value {
        let (_, next) = daily_refresh_times(now_ms());
        let completed = self.db.get().get_meta("popscore_completed");
        let state = self.lock();
        json!({
            "configured": self.igdb.configured(),
            "running": state.running,
            "job": state.job.clone(),
            "lastCompleted": timestamp_in_berlin(completed.as_deref()),
            "nextRefresh": timestamp_in_berlin(Some(&iso(next))),
        })
    }

    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        self.tick();
        self.request_cold();
        let popscore = self.clone();
        tokio::spawn(async move {
            loop {
                let (_, next) = daily_refresh_times(now_ms());
                let delay = (next - now_ms()).max(1) as u64;
                tokio::time::sleep(Duration::from_millis(delay)).await;
                popscore.tick();
            }
        })
    }

    pub fn tick(self: &Arc<Self>) {
        if !self.igdb.configured() {
            return;
        }
        let (latest, _) = daily_refresh_times(now_ms());
        let occurrence = iso(latest);
        let mut state = self.lock();
        if state.stopped {
            return;
        }
        if self.db.get().get_meta("popscore_scheduled").as_deref() != Some(occurrence.as_str()) {
            state.pending_daily = Some(occurrence);
            self.drain(&mut state);
        }
    }

    pub fn request_cold(self: &Arc<Self>) {
        if !self.igdb.configured() {
            return;
        }
        let mut state = self.lock();
        if state.stopped {
            return;
        }
        state.pending_cold = true;
        self.drain(&mut state);
    }

    fn drain(self: &Arc<Self>, state: &mut State) {
        if state.stopped || state.running {
            return;
        }
        if let Some(occurrence) = state.pending_daily.take() {
            self.db.get().set_meta("popscore_scheduled", &occurrence);
            self.launch(state, "scheduled");
        } else if state.pending_cold {
            state.pending_cold = false;
            if !self.db.get().popularity_game_ids(true).is_empty() {
                self.launch(state, "cold");
            }
        }
    }

    pub fn refresh(self: &Arc<Self>) -> RefreshResult {
        let mut state = self.lock();
        if state.stopped || !self.igdb.configured() {
            return RefreshResult::Unavailable;
        }
        if state.running {
            return RefreshResult::Running;
        }
        self.launch(&mut state, "manual");
        RefreshResult::Started
    }

    fn launch(self: &Arc<Self>, state: &mut State, trigger: &'static str) {
        let cancel = Cancel::new();
        state.cancel = Some(cancel.clone());
        state.running = true;
        let done = Arc::new(tokio::sync::Notify::new());
        state.done = Some(done.clone());
        let id = uuid_v4();
        self.update(
            state,
            &[
                ("id", json!(id)),
                ("trigger", json!(trigger)),
                ("state", json!("fetching_list")),
                ("completed", json!(0)),
                ("total", json!(0)),
                ("startedAt", json!(now_iso())),
                ("endedAt", Value::Null),
                ("error", Value::Null),
            ],
        );
        let popscore = self.clone();
        tokio::spawn(async move {
            // Work starts after the request that started it has been answered
            tokio::task::yield_now().await;
            popscore.run(trigger, &cancel).await;
            let mut state = popscore.lock();
            state.running = false;
            state.cancel = None;
            state.done = None;
            done.notify_waiters();
            popscore.drain(&mut state);
        });
    }

    async fn run(&self, trigger: &str, cancel: &Cancel) {
        let result: Result<(), IgdbError> = async {
            if cancel.is_cancelled() {
                return Err(IgdbError::Aborted);
            }
            let ids = self.db.get().popularity_game_ids(trigger == "cold");
            self.update(&mut self.lock(), &[("total", json!(ids.len()))]);
            for chunk in ids.chunks(self.batch_size) {
                self.update(&mut self.lock(), &[("state", json!("fetching_metrics"))]);
                let scores = self.igdb.popularity_by_ids(chunk, Some(cancel)).await?;
                if cancel.is_cancelled() {
                    return Err(IgdbError::Aborted);
                }
                self.update(&mut self.lock(), &[("state", json!("saving_batch"))]);
                self.db.get().save_popularity(&scores, &now_iso());
                let mut state = self.lock();
                let completed = state.job.get("completed").and_then(Value::as_i64).unwrap_or(0) + scores.len() as i64;
                self.update(&mut state, &[("completed", json!(completed))]);
            }
            let ended = now_iso();
            self.db.get().set_meta("popscore_completed", &ended);
            self.update(&mut self.lock(), &[("state", json!("completed")), ("endedAt", json!(ended))]);
            Ok(())
        }
        .await;
        if let Err(error) = result {
            let canceled = cancel.is_cancelled();
            if !canceled {
                eprintln!("PopScore refresh failed: {error}");
            }
            let message = if canceled { Value::Null } else { json!("Refreshing IGDB popularity failed; completed batches were retained. Try again.") };
            self.update(
                &mut self.lock(),
                &[("state", json!(if canceled { "canceled" } else { "failed" })), ("endedAt", json!(now_iso())), ("error", message)],
            );
        }
    }

    pub fn cancel(&self) {
        let mut state = self.lock();
        if !state.running {
            return;
        }
        state.pending_cold = false;
        self.update(&mut state, &[("state", json!("canceling"))]);
        if let Some(c) = &state.cancel {
            c.cancel();
        }
    }

    /// Stops scheduling, cancels a running refresh and waits for it to end
    pub async fn stop(&self) {
        let done = {
            let mut state = self.lock();
            state.stopped = true;
            state.done.clone()
        };
        self.cancel();
        if let Some(done) = done {
            let notified = done.notified();
            if self.lock().running {
                notified.await;
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.lock().running
    }
}

/// crypto.randomUUID()
fn uuid_v4() -> String {
    use rand::RngExt;
    let mut b: [u8; 16] = rand::rng().random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}
