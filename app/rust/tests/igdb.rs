// test/igdb.test.js against the Rust IGDB client (a fake IGDB/Twitch over HTTP)

mod common;

use common::*;
use gamereleases::cancel::Cancel;
use gamereleases::igdb::{Igdb, IgdbError, map_game, release_day};
use gamereleases::views::cover_url;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const NOV14: i64 = 1794614400;
const NOV20: i64 = 1795132800;

#[derive(Clone, Debug)]
struct Call {
    path: String,
    body: String,
}

/// A fake IGDB answering API calls with `reply(call number, path, body)`; token calls answer `tok`
async fn fake(reply: impl Fn(usize, &str, &str) -> (u16, Value) + Send + Sync + 'static) -> (Igdb, Arc<Mutex<Vec<Call>>>) {
    let calls: Arc<Mutex<Vec<Call>>> = Arc::default();
    let log = calls.clone();
    let base = serve(handler(move |path, body| {
        log.lock().unwrap().push(Call { path: path.to_string(), body: body.to_string() });
        if path.starts_with("/token") {
            return token_reply();
        }
        let n = log.lock().unwrap().iter().filter(|c| !c.path.starts_with("/token")).count();
        let (status, value) = reply(n, path, body);
        (status, value.to_string())
    }))
    .await;
    (Igdb::new(igdb_config(&base), gamereleases::http_client()), calls)
}

fn api_calls(calls: &Arc<Mutex<Vec<Call>>>, path: &str) -> Vec<Call> {
    calls.lock().unwrap().iter().filter(|c| c.path == path).cloned().collect()
}

#[test]
fn map_game_keeps_dated_releases_with_readable_platform_names_and_skips_tbd() {
    let game = map_game(&json!({
        "id": 1, "name": "Example Quest", "slug": "example-quest", "url": "https://www.igdb.com/games/example-quest", "hypes": 12,
        "cover": { "image_id": "co1" }, "screenshots": [{ "image_id": "sc1" }], "videos": [{ "video_id": "abc" }],
        "release_dates": [
            { "date": NOV14, "date_format": 0, "platform": { "name": "PlayStation 5", "abbreviation": "PS5" } },
            { "date": NOV14, "date_format": 0, "platform": { "name": "Xbox Series X|S", "abbreviation": "Series X|S" } },
            { "date": NOV14 + 3600, "date_format": 0, "platform": { "name": "PlayStation 5" } },
            { "date": NOV20, "category": 0, "platform": { "name": "PC (Microsoft Windows)", "abbreviation": "PC" } },
            { "date": NOV20, "human": "Nov 20, 2026", "platform": { "name": "Nintendo Switch 2" } },
            { "date": NOV20, "date_format": 2, "human": "2026", "platform": { "name": "Nintendo Switch" } },
            { "date": NOV20, "human": "Q4 2026", "platform": { "name": "Android" } },
            { "date": NOV20, "date_format": 0, "platform": 34 },
            { "human": "TBD", "platform": { "name": "iOS" } }
        ]
    }));
    let releases: Vec<(&str, &str, &str)> = game.releases.iter().map(|r| (r.day.as_str(), r.platform.as_str(), r.precision.as_str())).collect();
    assert_eq!(
        releases,
        [
            ("2026-11-14", "PlayStation 5", "day"),
            ("2026-11-14", "Xbox Series X", "day"),
            ("2026-11-20", "PC", "day"),
            ("2026-11-20", "Switch 2", "day"),
            ("2026-12-31", "Switch", "year"),
            ("2026-12-31", "Android", "quarter"),
        ]
    );
    assert_eq!(game.cover_image_id.as_deref(), Some("co1"));
    assert_eq!(game.art_image_id.as_deref(), Some("sc1"));
    assert_eq!(game.video_id.as_deref(), Some("abc"));
    assert_eq!(game.hypes, 12);
    assert_eq!(cover_url("co1", "t_cover_big"), "https://images.igdb.com/igdb/image/upload/t_cover_big/co1.jpg");
    assert_eq!(cover_url("", "t_cover_big"), "");
}

#[tokio::test]
async fn igdb_client_authenticates_once_paginates_and_sends_apicalypse_queries() {
    let (client, calls) = fake(|_, path, body| {
        if path.ends_with("/games/count") {
            return (200, json!({ "count": 501 }));
        }
        if body.contains("offset 0;") {
            (200, Value::Array((1..=500).map(|i| json!({ "id": i, "name": format!("Game {i}") })).collect()))
        } else {
            (200, json!([{ "id": 501, "name": "Last" }]))
        }
    })
    .await;
    let mut progress = Vec::new();
    let games = client.games_releasing_between(100, 200, |fetched, total| progress.push((fetched, total))).await.unwrap();
    assert_eq!(games.len(), 501);
    assert_eq!(progress, [(0, Some(501)), (500, Some(501)), (501, Some(501))]);
    let count = api_calls(&calls, "/v4/games/count");
    assert_eq!(count[0].body, "where release_dates.date >= 100 & release_dates.date < 200;");
    let tokens: Vec<Call> = calls.lock().unwrap().iter().filter(|c| c.path.starts_with("/token")).cloned().collect();
    assert_eq!(tokens.len(), 1);
    assert!(tokens[0].path.contains("grant_type=client_credentials"));
    let api = api_calls(&calls, "/v4/games");
    assert_eq!(api.len(), 2);
    assert!(api[0].body.contains("where release_dates.date >= 100 & release_dates.date < 200;"));
    assert!(api[1].body.contains("offset 500;"));
}

#[tokio::test]
async fn igdb_client_refreshes_an_expired_token_once_on_401() {
    let (client, calls) = fake(|n, _, _| if n == 1 { (401, json!({})) } else { (200, json!([{ "id": 7, "name": "Seven" }])) }).await;
    let games = client.games_by_ids(&[7]).await.unwrap();
    assert_eq!(games[0].name, "Seven");
    assert_eq!(calls.lock().unwrap().iter().filter(|c| c.path.starts_with("/token")).count(), 2);
}

#[tokio::test]
async fn igdb_client_search_neutralises_quotes_and_reports_errors() {
    let (client, calls) = fake(|_, _, _| (400, json!({ "message": "bad" }))).await;
    let error = client.search("a\"\\b").await.unwrap_err();
    assert!(error.to_string().contains("IGDB games failed with HTTP 400"), "{error}");
    assert!(api_calls(&calls, "/v4/games")[0].body.starts_with("search \"a  b\"; fields "));
    let unconfigured = Igdb::new(gamereleases::config::IgdbConfig::default(), gamereleases::http_client());
    assert!(!unconfigured.configured());
}

#[tokio::test]
async fn popularity_fetch_batches_and_paginates_both_primitives_preserving_successful_zeros() {
    let ids: Vec<i64> = (1..=501).collect();
    let (client, calls) = fake(|n, _, _| match n {
        1 => (200, Value::Array((1..=500).map(|id| json!({ "game_id": id, "popularity_type": 1, "value": 0.4 })).collect())),
        2 => (200, json!([{ "game_id": 1, "popularity_type": 2, "value": 0.8 }])),
        _ => (200, json!([])),
    })
    .await;
    let scores = client.popularity_by_ids(&ids, None).await.unwrap();
    let requests = api_calls(&calls, "/v4/popularity_primitives");
    assert_eq!(requests.len(), 3);
    assert_eq!((scores[0].id, scores[0].visits, scores[0].want_to_play), (1, 0.4, 0.8));
    let last = scores.last().unwrap();
    assert_eq!((last.id, last.visits, last.want_to_play), (501, 0.0, 0.0));
    assert!(requests[0].body.contains("popularity_type = (1,2)"));
    assert!(requests[1].body.contains("offset 500"));
    assert!(requests[2].body.contains("game_id = (501)"));
}

#[tokio::test]
async fn popularity_rejects_malformed_values_and_aborts_without_another_api_request() {
    let (client, calls) = fake(|_, _, _| (200, json!([{ "game_id": 1, "popularity_type": 2, "value": "bad" }]))).await;
    let error = client.popularity_by_ids(&[1], None).await.unwrap_err();
    assert!(error.to_string().contains("Invalid IGDB popularity primitive"));
    let cancel = Cancel::new();
    cancel.cancel();
    let before = calls.lock().unwrap().len();
    assert_eq!(client.popularity_by_ids(&[1], Some(&cancel)).await.unwrap_err(), IgdbError::Aborted);
    assert_eq!(calls.lock().unwrap().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn overlapping_igdb_requests_share_rate_limit_admission_and_canceled_waits_do_not_poison_it() {
    let times: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let log = times.clone();
    let (client, _) = fake(move |_, _, _| {
        log.lock().unwrap().push(Instant::now());
        (200, json!([]))
    })
    .await;
    let client = Arc::new(client);
    client.query("games", "", None).await.unwrap();
    times.lock().unwrap().clear();
    let (a, b, c) = tokio::join!(client.query("games", "", None), client.query("popularity_primitives", "", None), client.query("games", "", None));
    a.unwrap();
    b.unwrap();
    c.unwrap();
    {
        let t = times.lock().unwrap();
        assert!(t[1] - t[0] >= std::time::Duration::from_millis(290));
        assert!(t[2] - t[1] >= std::time::Duration::from_millis(290));
    }
    let cancel = Cancel::new();
    let waiting = {
        let client = client.clone();
        let cancel = cancel.clone();
        tokio::spawn(async move { client.query("games", "", Some(&cancel)).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    cancel.cancel();
    assert_eq!(waiting.await.unwrap().unwrap_err(), IgdbError::Aborted);
    client.query("games", "", None).await.unwrap();
    assert_eq!(times.lock().unwrap().len(), 4);
}

#[test]
fn tentative_dates_anchor_to_the_last_day_of_their_period() {
    let at = |human: &str, extra: Value| {
        let mut r = json!({ "human": human, "date": NOV20 });
        for (k, v) in extra.as_object().unwrap() {
            r[k] = v.clone();
        }
        release_day(&r)
    };
    let d = |day: &str, p: &'static str| Some((day.to_string(), p));
    assert_eq!(at("Nov 2026", json!({ "date_format": 1 })), d("2026-11-30", "month"));
    assert_eq!(at("Feb 2028", json!({})), d("2028-02-29", "month"));
    assert_eq!(at("Q1 2027", json!({ "category": 3 })), d("2027-03-31", "quarter"));
    assert_eq!(at("Q2 2027", json!({})), d("2027-06-30", "quarter"));
    assert_eq!(at("Q3 2027", json!({})), d("2027-09-30", "quarter"));
    assert_eq!(at("Q4 2026", json!({ "date_format": 6 })), d("2026-12-31", "quarter"));
    assert_eq!(at("2027", json!({ "date_format": 2 })), d("2027-12-31", "year"));
    assert_eq!(at("Nov 14, 2026", json!({ "date": NOV14 })), d("2026-11-14", "day"));
    // Numeric fallback when the human text is missing
    assert_eq!(release_day(&json!({ "date_format": 1, "y": 2027, "m": 3, "date": NOV20 })), d("2027-03-31", "month"));
    assert_eq!(release_day(&json!({ "date_format": 5, "y": 2027 })), d("2027-09-30", "quarter"));
    assert_eq!(release_day(&json!({ "date_format": 2, "date": NOV20 })), d("2026-12-31", "year"));
    // TBD and contradictory or unknown values are skipped
    assert_eq!(at("TBD", json!({ "date_format": 7 })), None);
    assert_eq!(at("TBD", json!({})), None);
    assert_eq!(release_day(&json!({ "date_format": 0 })), None);
    assert_eq!(at("Foo 2026", json!({})), None);
}
