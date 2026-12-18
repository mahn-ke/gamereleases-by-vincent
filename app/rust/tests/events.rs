// test/events.test.js: event names, airing order, live state, EventSync and the events page

mod common;

use common::*;
use gamereleases::clock;
use gamereleases::db::Event;
use gamereleases::events::{Video, event_state, is_showcase, name_tokens, order_event_games};
use gamereleases::eventsync::EventSync;
use gamereleases::igdb::Igdb;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The clock is process-wide: tests that freeze it run one at a time
static CLOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[test]
fn names_compare_without_case_punctuation_or_roman_numerals() {
    assert_eq!(name_tokens("The Witcher IV"), name_tokens("the witcher 4"));
    assert_eq!(name_tokens("Sword & Fairy: The Twin Blades"), name_tokens("Sword and Fairy - The Twin Blades"));
    assert_eq!(name_tokens("Lufona: Lior's Nocturne"), ["lufona", "liors", "nocturne"]);
}

#[test]
fn without_a_curated_order_games_follow_the_order_their_trailers_were_added() {
    let video = |id, game_id, video_id: &str| Video { id, game_id, video_id: Some(video_id.into()) };
    let order = order_event_games("Some Direct", &[30, 10, 20, 40], &[video(902, 10, "b"), video(901, 20, "a"), video(903, 20, "c")], &HashMap::new());
    let order: Vec<(i64, Option<String>)> = order.into_iter().map(|e| (e.game_id, e.video_id)).collect();
    assert_eq!(order, [(20, Some("a".into())), (10, Some("b".into())), (30, None), (40, None)]);
}

#[test]
fn a_curated_order_wins_exact_names_before_prefixes_unknown_games_last() {
    // The curated lists are compiled in (event-orders.js); The Game Awards 2026 lists Humankind II,
    // BioShock: Memento Mori, BioShock (alias BioShock Remake), The Witcher IV and The Cube in this order
    let names: HashMap<i64, String> = [(1, "BioShock"), (2, "BioShock: Memento Mori"), (3, "The Witcher 4"), (4, "Surprise Reveal"), (5, "Humankind 2"), (6, "The Cube: Deluxe")]
        .into_iter()
        .map(|(id, name)| (id, name.to_string()))
        .collect();
    let order = order_event_games("The Game Awards 2026", &[1, 2, 3, 4, 5, 6], &[], &names);
    assert_eq!(order.iter().map(|e| e.game_id).collect::<Vec<_>>(), [5, 2, 1, 3, 6, 4]);
}

#[test]
fn event_state_needs_both_start_and_end_to_be_live() {
    let e = |start: Option<i64>, end: Option<i64>| Event { start_time: start, end_time: end, ..Event::default() };
    assert_eq!(event_state(&e(Some(100), Some(200)), 150), "live");
    assert_eq!(event_state(&e(Some(100), Some(200)), 50), "upcoming");
    assert_eq!(event_state(&e(Some(100), Some(200)), 250), "past");
    assert_eq!(event_state(&e(Some(100), None), 150), "past");
    assert_eq!(event_state(&e(None, None), 150), "unscheduled");
}

#[test]
fn only_the_big_showcases_are_shown() {
    for name in [
        "Summer Game Fest 2026", "The Game Awards 2026", "Nintendo Direct", "Nintendo Direct Mini: Partner Showcase", "Xbox Games Showcase 2026",
        "Xbox Developer Direct", "PlayStation Showcase", "State of Play", "PC Gaming Show 2026", "gamescom Opening Night Live 2026",
        "Gamescom ONL: Opening Night Live", "Pikmin Day Direct 11.1.2026", "The Legend of Zelda 40th Anniversary Direct",
        "ID@Xbox October 2026 Showcase", "XBOX Tokyo Game Show 2026", "PC Gaming Show Tokyo Direct 2026", "State of Play: 2026-9-3",
        "Nintendo Direct: Partner Showcase 2.5.2026", "Xbox @ Gamescom 2026",
    ] {
        assert!(is_showcase(name), "{name}");
    }
    for name in [
        "Ubisoft Forward", "Tokyo Game Show 2026", "EVO 2026", "Gamescom 2026", "Wholesome Direction", "GDC 2026",
        "Harvest of Terror 2026: A Horror Game Awards Showcase", "Day of the Devs: Summer Game Fest Digital Showcase 2026",
        "Women-Led Games Showcase: Summer Game Fest 2026 Edition", "Super Smash Bros. Ultimate Modding Direct 3.14.2026",
        "New Super Mario Bros. Modding Direct 2026", "Monster Taming Direct 09.12.2026", "Game Devs of Color Expo Direct 2026",
    ] {
        assert!(!is_showcase(name), "{name}");
    }
}

/// fakeIgdb() of events.test.js over HTTP; `calls` names each API call like the JS fake
struct FakeIgdb {
    igdb: Arc<Igdb>,
    events: Arc<Mutex<Vec<Value>>>,
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

fn ids_in(body: &str) -> Vec<i64> {
    let start = body.find("where id = (").map(|i| i + 12);
    match start {
        Some(start) => body[start..body[start..].find(')').unwrap() + start].split(',').map(|n| n.trim().parse().unwrap()).collect(),
        None => Vec::new(),
    }
}

async fn fake_igdb(events: Vec<Value>) -> FakeIgdb {
    let events = Arc::new(Mutex::new(events));
    let calls: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let (list, log) = (events.clone(), calls.clone());
    let pc = json!([{ "date": 1803859200, "date_format": 0, "platform": { "name": "PC (Microsoft Windows)" } }]);
    let base = serve(handler(move |path, body| {
        if path.starts_with("/token") {
            return token_reply();
        }
        let list = list.lock().unwrap();
        let (name, reply) = match path {
            "/v4/events" if body.contains("where id = ") && !body.contains("where id = (") => {
                let id: i64 = body.split("where id = ").nth(1).unwrap().trim_end_matches(';').trim().parse().unwrap();
                ("eventById", Value::Array(list.iter().filter(|e| e["id"] == id).cloned().collect()))
            }
            "/v4/events" => ("events", Value::Array(list.clone())),
            "/v4/game_videos" => ("gameVideos", Value::Array(ids_in(body).iter().map(|id| json!({ "id": id, "game": id - 800, "video_id": format!("yt{id}") })).collect())),
            "/v4/games" => {
                let games: Vec<Value> = ids_in(body)
                    .into_iter()
                    .filter_map(|id| match id {
                        101 => Some(json!({ "id": 101, "name": "Opening Indie" })),
                        102 => Some(json!({ "id": 102, "name": "Big Sequel", "release_dates": pc })),
                        103 => Some(json!({ "id": 103, "name": "One More Thing" })),
                        _ => None,
                    })
                    .collect();
                ("gamesByIds", Value::Array(games))
            }
            other => panic!("unexpected call {other}"),
        };
        log.lock().unwrap().push((name.to_string(), body.to_string()));
        (200, reply.to_string())
    }))
    .await;
    FakeIgdb { igdb: Arc::new(Igdb::new(igdb_config(&base), gamereleases::http_client())), events, calls }
}

impl FakeIgdb {
    fn names(&self) -> Vec<String> {
        self.calls.lock().unwrap().iter().map(|(n, _)| n.clone()).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn event_sync_stores_events_with_ordered_games_and_skips_unchanged_ones() {
    let _clock = CLOCK.lock().await;
    clock::freeze(Some(ms("2026-12-11T12:00:00Z")));
    let seeded = seeded();
    let start = ms("2026-12-11T01:30:00Z") / 1000;
    let event = json!({ "id": 7, "name": "The Game Awards 2026", "slug": "the-game-awards-2026", "start_time": start, "end_time": start + 4 * 3600,
        "games": [102, 101], "videos": [901, 902], "updated_at": 1, "event_logo": { "image_id": "logo1" } });
    let fake = fake_igdb(vec![event]).await;
    let sync = EventSync::new(seeded.db.clone(), fake.igdb.clone(), None);
    assert_eq!(sync.run().await.unwrap(), 1);
    let saved = seeded.store().get_event("the-game-awards-2026").unwrap();
    assert_eq!(saved.logo, "logo1");
    let games = seeded.store().event_games(saved.id, seeded.alice.id, "2026-12-11");
    assert_eq!(games.iter().map(|g| (g.id, g.position, g.video.as_str())).collect::<Vec<_>>(), [(101, 1, "yt901"), (102, 2, "yt902")]);
    assert_eq!(games[1].day, "2027-03-01");

    fake.calls.lock().unwrap().clear();
    assert_eq!(sync.run().await.unwrap(), 0, "unchanged updated_at is skipped");
    assert_eq!(fake.names(), ["events"]);
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn live_events_are_refreshed_every_minute_only_between_start_and_end() {
    let _clock = CLOCK.lock().await;
    clock::freeze(Some(ms("2026-12-11T01:00:00Z")));
    let seeded = seeded();
    let start = ms("2026-12-11T01:30:00Z") / 1000;
    let event = json!({ "id": 7, "name": "Xbox Games Showcase", "slug": "show", "start_time": start, "end_time": start + 3600, "games": [101], "videos": [901], "updated_at": 1 });
    let undated = json!({ "id": 8, "name": "Nintendo Direct", "slug": "someday", "start_time": null, "games": [], "videos": [], "updated_at": 1 });
    let fake = fake_igdb(vec![event, undated]).await;
    let sync = EventSync::new(seeded.db.clone(), fake.igdb.clone(), None);
    sync.run().await.unwrap();

    fake.calls.lock().unwrap().clear();
    assert_eq!(sync.refresh_live().await, 0);
    assert!(fake.names().is_empty(), "nothing is polled before the show starts");

    clock::freeze(Some(ms("2026-12-11T02:00:00Z")));
    {
        let mut events = fake.events.lock().unwrap();
        events[0]["games"] = json!([101, 103]);
        events[0]["videos"] = json!([901, 903]);
        events[0]["updated_at"] = json!(2);
    }
    assert_eq!(sync.refresh_live().await, 1);
    assert_eq!(fake.names(), ["eventById", "gameVideos", "gamesByIds"]);
    assert_eq!(ids_in(&fake.calls.lock().unwrap()[2].1), [103], "only new games are fetched while live");
    assert_eq!(seeded.store().event_games(7, 0, "0000-00-00").iter().map(|g| g.id).collect::<Vec<_>>(), [101, 103]);

    clock::freeze(Some(ms("2026-12-11T03:00:00Z")));
    fake.calls.lock().unwrap().clear();
    assert_eq!(sync.refresh_live().await, 0);
    assert!(fake.names().is_empty(), "nothing is polled after the show ends");
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn event_sync_skips_everything_but_showcases() {
    let _clock = CLOCK.lock().await;
    let seeded = seeded();
    let fake = fake_igdb(vec![
        json!({ "id": 1, "name": "Tokyo Game Show 2026", "slug": "tgs", "start_time": 1, "games": [101], "videos": [], "updated_at": 1 }),
        json!({ "id": 2, "name": "Nintendo Direct", "slug": "nd", "start_time": 1, "games": [102], "videos": [], "updated_at": 1 }),
    ])
    .await;
    EventSync::new(seeded.db.clone(), fake.igdb.clone(), None).run().await.unwrap();
    assert!(seeded.store().get_event("tgs").is_none());
    assert!(seeded.store().get_event("nd").is_some());
}

#[test]
fn upcoming_events_count_down_in_berlin_days() {
    use gamereleases::i18n::translator;
    use gamereleases::views::{Ctx, events_page, init_assets};
    init_assets();
    let now = ms("2026-12-11T12:00:00Z") / 1000;
    let event = |id: i64, start: i64| Event { id, slug: format!("e{id}"), name: format!("Xbox {id}"), start_time: Some(start), end_time: Some(start + 3600), ..Event::default() };
    let events = [event(1, now + 3 * 3600), event(2, now + 86400), event(3, now + 5 * 86400), event(4, ms("2027-01-05T18:00:00Z") / 1000)];
    let refs: Vec<&Event> = events.iter().collect();
    let ctx = |locale: &str| Ctx {
        view_profile: "grid".into(),
        view_discovery: "grid".into(),
        t: translator(locale),
        user: None,
        friends_by_game: HashMap::new(),
        is_admin: false,
        today: "2026-12-11".into(),
        from: String::new(),
        path: "/events".into(),
        query: Default::default(),
        base_path: "/events".into(),
        platforms: Vec::new(),
        filter_override: false,
        all_platforms: Vec::new(),
        sync_note: String::new(),
        view: "events".into(),
        title: String::new(),
        top_title: String::new(),
    };
    let page = events_page(&ctx("en"), &refs, now, true, true, false, 0);
    for text in [">Today<", ">Tomorrow<", ">In 5 days<", ">December 2026<", ">January 2027<"] {
        assert!(page.contains(text), "{text}");
    }
    let de = events_page(&ctx("de"), &refs, now, true, true, false, 0);
    for text in [">Heute<", ">Morgen<", ">In 5 Tagen<", ">Dezember 2026<", ">Januar 2027<"] {
        assert!(de.contains(text), "{text}");
    }
}
