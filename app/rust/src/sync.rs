// sync.js: refreshes releases from IGDB every 6 hours (a window around today plus every tracked game)

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::clock::{iso, now_iso, now_ms};
use crate::config::Config;
use crate::db::Db;
use crate::igdb::{Igdb, IgdbError};
use crate::popscore::PopScore;
use crate::timeutil::{add_days, day_in_berlin, day_unix};

#[derive(Default)]
struct State {
    running: bool,
    /// { phase, fetched, total, startedAt }
    progress: Option<Value>,
    last_error: Option<Value>,
    last_result: Option<Value>,
    next_run_at: Option<String>,
}

pub struct Sync {
    db: Arc<Db>,
    igdb: Arc<Igdb>,
    config: Config,
    popscore: Option<Arc<PopScore>>,
    state: Mutex<State>,
    /// Held while a run is in progress (shutdown waits for it)
    pub run_lock: tokio::sync::Mutex<()>,
}

impl Sync {
    pub fn new(db: Arc<Db>, igdb: Arc<Igdb>, config: Config, popscore: Option<Arc<PopScore>>) -> Sync {
        Sync { db, igdb, config, popscore, state: Mutex::new(State::default()), run_lock: tokio::sync::Mutex::new(()) }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tracked games are refreshed individually so reminders outside the window stay current
    pub async fn refresh_tracked(&self) -> Result<usize, IgdbError> {
        let ids = self.db.get().tracked_game_ids();
        if ids.is_empty() || !self.igdb.configured() {
            return Ok(0);
        }
        let games = self.igdb.games_by_ids(&ids).await?;
        self.db.get().upsert_games(&games);
        if let Some(p) = &self.popscore {
            p.request_cold();
        }
        Ok(games.len())
    }

    fn set_progress(&self, fields: &[(&str, Value)]) {
        let mut state = self.state();
        if let Some(Value::Object(progress)) = state.progress.as_mut() {
            for (key, value) in fields {
                progress.insert(key.to_string(), value.clone());
            }
        }
    }

    pub async fn run(&self) -> Result<(), IgdbError> {
        // A run in progress is not started again
        let Ok(_guard) = self.run_lock.try_lock() else { return Ok(()) };
        if !self.igdb.configured() {
            eprintln!("IGDB sync skipped: TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET are not set");
            return Ok(());
        }
        let today = day_in_berlin(crate::clock::now_s());
        let from = day_unix(&add_days(&today, -self.config.sync_days_back));
        let to = day_unix(&add_days(&today, self.config.sync_days_ahead + 1));
        {
            let mut state = self.state();
            state.running = true;
            state.progress = Some(json!({ "phase": "window", "fetched": 0, "total": null, "startedAt": now_iso() }));
        }
        let result = self.run_window(from, to).await;
        let mut state = self.state();
        if let Err(error) = &result {
            state.last_error = Some(json!({ "message": error.to_string(), "at": now_iso() }));
        }
        state.running = false;
        state.progress = None;
        result
    }

    async fn run_window(&self, from: i64, to: i64) -> Result<(), IgdbError> {
        let games = self
            .igdb
            .games_releasing_between(from, to, |fetched, total| self.set_progress(&[("fetched", json!(fetched)), ("total", json!(total))]))
            .await?;
        self.set_progress(&[("phase", json!("saving"))]);
        self.db.get().upsert_games(&games);
        if let Some(p) = &self.popscore {
            p.request_cold();
        }
        self.set_progress(&[("phase", json!("tracked"))]);
        let tracked = self.refresh_tracked().await?;
        {
            let store = self.db.get();
            store.set_meta("last_sync", &now_iso());
            store.prune_sessions();
        }
        let mut state = self.state();
        state.last_error = None;
        state.last_result = Some(json!({ "games": games.len(), "tracked": tracked }));
        println!("IGDB sync: {} games in window, {tracked} tracked refreshed", games.len());
        Ok(())
    }

    /// { configured, running, progress, lastSync, lastResult, lastError, nextRun }
    pub fn status(&self) -> Value {
        let last_sync = self.db.get().get_meta("last_sync");
        let state = self.state();
        json!({
            "configured": self.igdb.configured(),
            "running": state.running,
            "progress": state.progress.clone(),
            "lastSync": last_sync,
            "lastResult": state.last_result.clone(),
            "lastError": state.last_error.clone(),
            "nextRun": state.next_run_at.clone(),
        })
    }

    pub fn start(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let sync = self.clone();
        tokio::spawn(async move {
            let interval = Duration::from_millis(sync.config.sync_interval_ms);
            loop {
                sync.state().next_run_at = Some(iso(now_ms() + sync.config.sync_interval_ms as i64));
                // Runs in its own task, so a slow run does not delay the next tick
                let job = sync.clone();
                tokio::spawn(async move {
                    if let Err(error) = job.run().await {
                        eprintln!("IGDB sync failed: {error}");
                    }
                });
                tokio::time::sleep(interval).await;
            }
        })
    }
}
