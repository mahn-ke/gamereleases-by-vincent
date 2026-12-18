// EventSync of events.js: showcase events every 6 hours, live ones every minute

use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::clock::{now_iso, now_s};
use crate::db::{Db, NewEvent};
use crate::events::{Video, is_showcase, order_event_games};
use crate::igdb::{Igdb, IgdbError};
use crate::popscore::PopScore;

pub struct EventSync {
    db: Arc<Db>,
    igdb: Arc<Igdb>,
    popscore: Option<Arc<PopScore>>,
    pub lookback_days: i64,
    pub interval: Duration,
    pub live_interval: Duration,
    progress: Mutex<Option<(usize, usize)>>,
    pub run_lock: tokio::sync::Mutex<()>,
    refreshing_live: AtomicBool,
}

impl EventSync {
    pub fn new(db: Arc<Db>, igdb: Arc<Igdb>, popscore: Option<Arc<PopScore>>) -> EventSync {
        EventSync {
            db,
            igdb,
            popscore,
            lookback_days: 400,
            interval: Duration::from_secs(6 * 60 * 60),
            live_interval: Duration::from_secs(60),
            progress: Mutex::new(None),
            run_lock: tokio::sync::Mutex::new(()),
            refreshing_live: AtomicBool::new(false),
        }
    }

    fn since(&self) -> i64 {
        now_s() - self.lookback_days * 86400
    }

    fn running(&self) -> bool {
        self.run_lock.try_lock().is_err()
    }

    /// Saves one IGDB event with its games. Unchanged events are skipped unless forced;
    /// `all_games` refetches every game (release dates may have moved), otherwise only new ones.
    pub async fn save(&self, event: &NewEvent, force: bool, all_games: bool) -> Result<bool, IgdbError> {
        if !force && event.updated_at.is_some() && self.db.get().event_igdb_updated_at(event.id) == event.updated_at {
            return Ok(false);
        }
        let videos = self.igdb.game_videos(&event.video_ids).await?;
        let mut seen = HashSet::new();
        let ids: Vec<i64> = event.game_ids.iter().copied().chain(videos.iter().filter_map(|v| v.game_id)).filter(|id| seen.insert(*id)).collect();
        let fetch: Vec<i64> = if all_games {
            ids.clone()
        } else {
            let store = self.db.get();
            ids.iter().copied().filter(|id| !store.game_exists(*id)).collect()
        };
        if !fetch.is_empty() {
            let games = self.igdb.games_by_ids(&fetch).await?;
            self.db.get().upsert_games(&games);
        }
        let store = self.db.get();
        let names = store.game_names(&ids);
        let videos: Vec<Video> = videos.iter().filter_map(|v| v.game_id.map(|game_id| Video { id: v.id, game_id, video_id: v.video_id.clone() })).collect();
        store.upsert_event(event);
        let entries: Vec<(i64, Option<String>)> = order_event_games(&event.name, &event.game_ids, &videos, &names).into_iter().map(|e| (e.game_id, e.video_id)).collect();
        store.set_event_games(event.id, &entries);
        if !fetch.is_empty()
            && let Some(p) = &self.popscore
        {
            p.request_cold();
        }
        Ok(true)
    }

    pub async fn run(&self) -> Result<usize, IgdbError> {
        let Ok(_guard) = self.run_lock.try_lock() else { return Ok(0) };
        let result = self.run_locked().await;
        *self.progress.lock().unwrap() = None;
        result
    }

    async fn run_locked(&self) -> Result<usize, IgdbError> {
        if !self.igdb.configured() {
            return Ok(0);
        }
        let events: Vec<NewEvent> = self.igdb.events(self.since()).await?.into_iter().filter(|e| is_showcase(&e.name)).collect();
        let total = events.len();
        *self.progress.lock().unwrap() = Some((0, total));
        let mut changed = 0;
        for (done, event) in events.iter().enumerate() {
            match self.save(event, false, true).await {
                Ok(true) => changed += 1,
                Ok(false) => {}
                Err(error) => eprintln!("Syncing event {} failed: {error}", event.name),
            }
            *self.progress.lock().unwrap() = Some((done + 1, total));
        }
        self.db.get().set_meta("last_event_sync", &now_iso());
        println!("IGDB events: {total} recent or upcoming, {changed} updated");
        Ok(changed)
    }

    /// { configured, running, progress: { done, total } | null, lastSync }
    pub fn status(&self) -> Value {
        let progress = self.progress.lock().unwrap().map(|(done, total)| json!({ "done": done, "total": total }));
        json!({
            "configured": self.igdb.configured(),
            "running": self.running(),
            "progress": progress,
            "lastSync": self.db.get().get_meta("last_event_sync"),
        })
    }

    /// Each event live right now (between its IGDB start and end) is refreshed, adding only new games
    pub async fn refresh_live(&self) -> usize {
        if !self.igdb.configured() || self.running() || self.refreshing_live.swap(true, Ordering::SeqCst) {
            return 0;
        }
        let mut refreshed = 0;
        let live = self.db.get().live_events(now_s());
        for stored in live {
            let result = async {
                match self.igdb.event_by_id(stored.id).await? {
                    Some(event) => self.save(&event, false, false).await,
                    None => Ok(false),
                }
            }
            .await;
            match result {
                Ok(true) => refreshed += 1,
                Ok(false) => {}
                Err(error) => eprintln!("Live refresh of {} failed: {error}", stored.name),
            }
        }
        self.refreshing_live.store(false, Ordering::SeqCst);
        refreshed
    }

    pub fn start(self: &Arc<Self>) -> Vec<tokio::task::JoinHandle<()>> {
        let sync = self.clone();
        let main = tokio::spawn(async move {
            loop {
                let job = sync.clone();
                tokio::spawn(async move {
                    if let Err(error) = job.run().await {
                        eprintln!("IGDB event sync failed: {error}");
                    }
                });
                tokio::time::sleep(sync.interval).await;
            }
        });
        let sync = self.clone();
        let live = tokio::spawn(async move {
            loop {
                tokio::time::sleep(sync.live_interval).await;
                let job = sync.clone();
                tokio::spawn(async move {
                    job.refresh_live().await;
                });
            }
        });
        vec![main, live]
    }
}
