// test/popscore.test.js: the popularity refresh against a fake IGDB popularity endpoint

mod common;

use common::*;
use gamereleases::clock::{self, iso};
use gamereleases::db::PopularityScore;
use gamereleases::igdb::Igdb;
use gamereleases::popscore::{PopScore, RefreshResult};
use gamereleases::timeutil::{daily_refresh_times, timestamp_in_berlin};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

static CLOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Copy)]
enum Mode {
    /// Answer every request (all scores zero)
    Answer,
    /// Answer the first request, hang on the others until the client gives up
    HangAfterFirst,
    /// Hang on every request
    Hang,
    /// Hold the first request until `release`, answer the rest
    GateFirst,
    /// HTTP 500 for everything
    Fail,
}

struct Fake {
    igdb: Arc<Igdb>,
    /// Game ids of each popularity request
    calls: Arc<Mutex<Vec<Vec<i64>>>>,
    release: Arc<Notify>,
}

fn ids_in(body: &str) -> Vec<i64> {
    let start = body.find("game_id = (").unwrap() + 11;
    body[start..start + body[start..].find(')').unwrap()].split(',').map(|n| n.parse().unwrap()).collect()
}

async fn fake(mode: Mode) -> Fake {
    let calls: Arc<Mutex<Vec<Vec<i64>>>> = Arc::default();
    let release = Arc::new(Notify::new());
    let (log, gate) = (calls.clone(), release.clone());
    let base = serve(Arc::new(move |path: String, body: String| {
        let (log, gate) = (log.clone(), gate.clone());
        Box::pin(async move {
            if path.starts_with("/token") {
                return token_reply();
            }
            let n = {
                let mut calls = log.lock().unwrap();
                calls.push(ids_in(&body));
                calls.len()
            };
            match mode {
                Mode::Fail => return (500, "{}".into()),
                Mode::Hang => std::future::pending::<()>().await,
                Mode::HangAfterFirst if n > 1 => std::future::pending::<()>().await,
                Mode::GateFirst if n == 1 => gate.notified().await,
                _ => {}
            }
            (200, "[]".to_string())
        })
    }))
    .await;
    Fake { igdb: Arc::new(Igdb::new(igdb_config(&base), gamereleases::http_client())), calls, release }
}

fn job(pop: &PopScore) -> Value {
    pop.status()["job"].clone()
}

async fn idle(pop: &PopScore) {
    until(|| !pop.is_running()).await;
}

#[test]
fn daily_schedule_remains_at_0700_berlin_across_both_dst_transitions() {
    for (instant, latest, next) in [
        ("2026-03-28T07:00:00Z", "2026-03-28T06:00:00.000Z", "2026-03-29T05:00:00.000Z"),
        ("2026-03-29T04:59:59Z", "2026-03-28T06:00:00.000Z", "2026-03-29T05:00:00.000Z"),
        ("2026-10-24T06:00:00Z", "2026-10-24T05:00:00.000Z", "2026-10-25T06:00:00.000Z"),
        ("2026-10-25T06:00:00Z", "2026-10-25T06:00:00.000Z", "2026-10-26T06:00:00.000Z"),
    ] {
        let (l, n) = daily_refresh_times(ms(instant));
        assert_eq!((iso(l).as_str(), iso(n).as_str()), (latest, next), "{instant}");
    }
    assert_eq!(timestamp_in_berlin(Some("2026-12-21T14:12:23Z")).as_deref(), Some("2026/12/21 15:12:23 Europe/Berlin"));
}

#[tokio::test(flavor = "multi_thread")]
async fn cold_batches_skip_valid_zero_snapshots_and_pick_up_newly_cached_games() {
    let _clock = CLOCK.lock().await;
    let seeded = seeded();
    let fake = fake(Mode::Answer).await;
    let pop = PopScore::with_batch_size(seeded.db.clone(), fake.igdb.clone(), 3);
    seeded.store().save_popularity(&[PopularityScore { id: 1, visits: 0.0, want_to_play: 0.0 }], "2026-11-10T00:00:00Z");
    pop.request_cold();
    assert_eq!(pop.refresh(), RefreshResult::Running);
    idle(&pop).await;
    let calls = fake.calls.lock().unwrap().clone();
    assert_eq!(calls.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3, 1]);
    assert!(!calls.concat().contains(&1));
    assert_eq!(job(&pop)["completed"], 7);
    assert_eq!(job(&pop)["state"], "completed");
    pop.request_cold();
    assert!(!pop.is_running());
    seeded.store().upsert_games(&[game(90, "New game", 0, vec![])]);
    pop.request_cold();
    idle(&pop).await;
    assert_eq!(fake.calls.lock().unwrap().last().unwrap(), &[90]);
    assert!(seeded.store().popularity_game_ids(true).is_empty());
    pop.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_aborts_active_batch_but_retains_committed_batches_and_prior_scores() {
    let _clock = CLOCK.lock().await;
    let seeded = seeded();
    let fake = fake(Mode::HangAfterFirst).await;
    let pop = PopScore::with_batch_size(seeded.db.clone(), fake.igdb.clone(), 2);
    seeded.store().save_popularity(&[PopularityScore { id: 3, visits: 1.0, want_to_play: 1.0 }], "2026-11-10T00:00:00Z");
    pop.refresh();
    until(|| job(&pop)["completed"] == 2).await;
    assert_eq!(pop.status()["running"], true);
    pop.cancel();
    idle(&pop).await;
    assert_eq!(job(&pop)["state"], "canceled");
    assert_eq!(pop.status()["lastCompleted"], Value::Null);
    let store = seeded.store();
    assert_eq!(store.db.query_row("select visits from game_popularity where game_id = 3", [], |r| r.get::<_, f64>(0)).unwrap(), 1.0);
    assert_eq!(store.db.query_row("select count(*) from game_popularity", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
    drop(store);
    pop.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn startup_fills_a_cold_cache_without_blocking_and_cancellation_does_not_restart_queued_cold_work() {
    let _clock = CLOCK.lock().await;
    clock::freeze(Some(ms("2026-11-15T12:00:00Z")));
    let seeded = seeded();
    let fake = fake(Mode::Hang).await;
    let pop = PopScore::new(seeded.db.clone(), fake.igdb.clone());
    let timer = pop.start();
    until(|| fake.calls.lock().unwrap().len() == 1).await;
    assert_eq!(job(&pop)["trigger"], "scheduled");
    assert_eq!(pop.status()["running"], true);
    pop.request_cold();
    pop.cancel();
    idle(&pop).await;
    assert_eq!(job(&pop)["state"], "canceled");
    assert_eq!(fake.calls.lock().unwrap().len(), 1);
    assert!(!pop.is_running());
    pop.tick();
    assert!(!pop.is_running(), "the same scheduled occurrence is not retried in a tight loop");
    timer.abort();
    pop.stop().await;
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn scheduled_refresh_is_independent_of_manual_runs_and_queues_behind_an_active_job() {
    let _clock = CLOCK.lock().await;
    clock::freeze(Some(ms("2026-11-15T05:59:00Z")));
    let seeded = seeded();
    let fake = fake(Mode::GateFirst).await;
    let pop = PopScore::new(seeded.db.clone(), fake.igdb.clone());
    let next = pop.status()["nextRefresh"].clone();
    pop.refresh();
    until(|| fake.calls.lock().unwrap().len() == 1).await;
    seeded.store().set_meta("popscore_scheduled", "2026-11-14T06:00:00.000Z");
    clock::freeze(Some(ms("2026-11-15T06:00:00Z")));
    pop.tick();
    assert_eq!(job(&pop)["trigger"], "manual", "the scheduled run waits for the manual one");
    fake.release.notify_one();
    until(|| fake.calls.lock().unwrap().len() == 2 && !pop.is_running()).await;
    assert_eq!(job(&pop)["trigger"], "scheduled");
    assert_eq!(seeded.store().get_meta("popscore_scheduled").as_deref(), Some("2026-11-15T06:00:00.000Z"));
    assert_ne!(pop.status()["nextRefresh"], next);
    assert_eq!(pop.status()["nextRefresh"], "2026/11/16 07:00:00 Europe/Berlin");
    pop.refresh();
    idle(&pop).await;
    assert_eq!(pop.status()["nextRefresh"], "2026/11/16 07:00:00 Europe/Berlin");
    pop.stop().await;
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn failures_preserve_cache_record_failure_and_interrupted_persisted_jobs_recover() {
    let _clock = CLOCK.lock().await;
    let seeded = seeded();
    let fake = fake(Mode::Fail).await;
    let pop = PopScore::new(seeded.db.clone(), fake.igdb.clone());
    seeded.store().save_popularity(&[PopularityScore { id: 1, visits: 0.4, want_to_play: 0.3 }], "2026-11-10T00:00:00Z");
    pop.refresh();
    idle(&pop).await;
    assert_eq!(job(&pop)["state"], "failed");
    assert_eq!(seeded.store().db.query_row("select visits from game_popularity where game_id = 1", [], |r| r.get::<_, f64>(0)).unwrap(), 0.4);
    seeded.store().set_meta("popscore_job", r#"{"state":"fetching_metrics","completed":3,"total":8}"#);
    let restored = PopScore::new(seeded.db.clone(), fake.igdb.clone());
    assert_eq!(job(&restored)["state"], "interrupted");
    assert_eq!(job(&restored)["completed"], 3);
    let timer = restored.start();
    idle(&restored).await;
    timer.abort();
    restored.stop().await;
    pop.stop().await;
}
