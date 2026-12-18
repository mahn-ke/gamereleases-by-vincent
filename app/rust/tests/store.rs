// Database scenarios of test/preferences.test.js, people.test.js (DEFAULT_FOLLOWS), auth.test.js
// (old databases gain the new user columns) and server.test.js (old releases cache is rebuilt)

mod common;

use common::*;
use gamereleases::db::{Db, PopularityScore};
use gamereleases::events::enabled_by_default;

fn s(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| p.to_string()).collect()
}

#[test]
fn all_requested_default_exclusions_and_aliases_are_disabled_other_platforms_enabled() {
    for platform in [
        "iOS", "Android", "Mac", "Linux", "browser", "Steam VR", "Meta Quest 2", "Meta Quest 3", "PSVR2", "Evercade", "visionOS", "neogeomvs",
        "neogeoaes", "ZXS", "Oculus Quest", "Handheld", "Arduboy", "SteamVR", "PlayStation VR2", "Web browser",
    ] {
        assert!(!enabled_by_default(platform), "{platform}");
    }
    for platform in ["PC", "PlayStation 5", "Xbox Series X", "Switch 2", "New console"] {
        assert!(enabled_by_default(platform), "{platform}");
    }
}

#[test]
fn preferences_survive_restart_and_disappearing_platforms_initialize_only_new_choices_and_isolate_users() {
    let dir = tempfile::tempdir().unwrap();
    let (alice, bob) = {
        let db = Db::open(dir.path()).unwrap();
        let store = db.get();
        let alice = store.upsert_user("alice", "alice", None, None, None);
        let bob = store.upsert_user("bob", "bob", None, None, None);
        assert_eq!(store.platform_preferences(alice.id, &s(&["PC", "iOS"])), s(&["PC"]));
        store.save_platform_preferences(alice.id, &s(&["PC", "iOS"]), &s(&["iOS"]));
        (alice, bob)
    };
    let db = Db::open(dir.path()).unwrap();
    let store = db.get();
    assert_eq!(store.platform_preferences(alice.id, &s(&["iOS", "New console", "Android"])), s(&["iOS", "New console"]));
    assert_eq!(store.platform_preferences(alice.id, &s(&["PC", "iOS"])), s(&["iOS"]));
    assert_eq!(store.platform_preferences(bob.id, &s(&["PC", "iOS"])), s(&["PC"]));
    assert_eq!(store.platform_preferences(0, &s(&["PC", "iOS"])), s(&["PC"]));
}

#[test]
fn one_ranking_everywhere_hypes_then_combined_score_then_reminders_within_dates_and_precision_groups() {
    let seeded = seeded();
    let store = seeded.store();
    store.upsert_games(&[
        game(20, "Visits winner", 0, vec![release("2026-11-14", "PC")]),
        game(21, "Want runner up", 0, vec![release("2026-11-14", "PC")]),
        game(22, "Month winner", 0, vec![estimate("2026-11-30", "PC", "month")]),
    ]);
    store.set_reminder(seeded.alice.id, 1, true);
    let score = |id, visits, want_to_play| PopularityScore { id, visits, want_to_play };
    store.save_popularity(&[score(20, 0.8, 0.2), score(21, 0.1, 0.7), score(22, 0.9, 0.9)], "2026-11-10T00:00:00Z");
    let ids = |games: Vec<gamereleases::db::Game>| games.iter().map(|g| g.id).collect::<Vec<_>>();
    let rows = store.releases_between("2026-11-14", "2026-11-30", 0, None);
    // Ova Magica (30 hypes) and Warhammer Survivors (20) first; without hypes, the combined score decides
    assert_eq!(rows.iter().filter(|g| g.day == "2026-11-14").map(|g| g.id).collect::<Vec<_>>(), [1, 2, 20, 21]);
    // Starfall Saga (50 hypes) before the more popular Month winner (no hypes)
    assert_eq!(rows.iter().filter(|g| g.day == "2026-11-30").map(|g| g.id).collect::<Vec<_>>(), [5, 22]);
    assert_eq!(ids(store.hot_releases("2026-11-14", "2026-12-31", 0, None, 60))[..3], [5, 1, 2]);
    assert_eq!(ids(store.games_by_ids(&[21, 22, 20, 1], 0, "0000-00-00")), [1, 22, 20, 21], "search results too");
    assert!(store.releases_between("2026-11-14", "2026-12-31", 0, Some(&[])).is_empty());
    assert!(store.hot_releases("2026-11-14", "2026-12-31", 0, Some(&[]), 60).is_empty());
    assert_eq!(ids(store.releases_between("2026-11-14", "2026-11-14", 0, Some(&s(&["PC"])))), [20, 21]);
    store.upsert_games(&[game(20, "Metadata refreshed", 0, vec![release("2026-11-14", "PC")])]);
    assert_eq!(ids(store.releases_between("2026-11-14", "2026-11-14", 0, Some(&s(&["PC"])))), [20, 21], "popularity survives a metadata refresh");
}

fn pairs() -> Vec<(String, String)> {
    vec![("user001".into(), "user002".into())]
}

#[test]
fn default_follows_apply_once_both_users_exist_in_either_login_order_and_only_once() {
    let seeded = seeded();
    let store = seeded.store();
    assert_eq!(store.apply_default_follows(&pairs()), 0, "neither exists");
    // The followee signs in first: still nothing to do
    let target = store.upsert_user("sub-user002", "user002", None, None, None);
    assert_eq!(store.apply_default_follows(&pairs()), 0);
    // The follower's first login applies it
    let follower = store.upsert_user("sub-user001", "user001", None, None, None);
    assert_eq!(store.apply_default_follows(&pairs()), 1);
    assert_eq!(store.following(follower.id).iter().map(|u| u.username.as_str()).collect::<Vec<_>>(), ["user002"]);
    // An unfollow sticks across later logins and restarts
    store.set_follow(follower.id, target.id, false);
    assert_eq!(store.apply_default_follows(&pairs()), 0);
    assert!(store.following(follower.id).is_empty());
}

#[test]
fn default_follows_also_apply_when_the_follower_signed_in_before_the_followee() {
    let seeded = seeded();
    let store = seeded.store();
    let follower = store.upsert_user("sub-user001", "user001", None, None, None);
    assert_eq!(store.apply_default_follows(&pairs()), 0);
    store.upsert_user("sub-user002", "user002", None, None, None);
    assert_eq!(store.apply_default_follows(&pairs()), 1);
    assert_eq!(store.following(follower.id).iter().map(|u| u.username.as_str()).collect::<Vec<_>>(), ["user002"]);
}

#[test]
fn existing_databases_gain_the_new_user_columns_with_mails_enabled() {
    let dir = tempfile::tempdir().unwrap();
    {
        let old = rusqlite::Connection::open(dir.path().join("gamereleases.sqlite")).unwrap();
        old.execute_batch(
            "create table users (id integer primary key, sub text not null unique, username text not null unique, email text, name text, ics_token text not null, created_at integer not null);
             insert into users (sub, username, email, ics_token, created_at) values ('s', 'old', 'old@example.test', 't', 1);
             create table login_states (state text primary key, verifier text not null, return_to text, created_at integer not null);",
        )
        .unwrap();
    }
    let db = Db::open(dir.path()).unwrap();
    let store = db.get();
    let user = store.get_user_by_username("old").unwrap();
    assert_eq!(user.email_notifications, 1);
    assert_eq!(user.email_synced_at, None);
    assert_eq!(store.upsert_user("s", "old", Some("new@example.test"), None, None).email, "new@example.test");
    assert!(store.get_user_by_username("old").unwrap().email_synced_at.unwrap() > 0);
}

#[test]
fn an_old_releases_cache_without_precision_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    {
        let old = rusqlite::Connection::open(dir.path().join("gamereleases.sqlite")).unwrap();
        old.execute_batch(
            "create table releases (game_id integer not null, day text not null, platform text not null, primary key (game_id, day, platform));
             insert into releases values (1, '2026-11-14', 'PC');",
        )
        .unwrap();
    }
    let db = Db::open(dir.path()).unwrap();
    let store = db.get();
    store.upsert_games(&[game(1, "Rebuilt", 0, vec![estimate("2026-11-30", "PC", "month")])]);
    let rows: Vec<(String, String)> = store.releases_between("2026-11-01", "2026-12-01", 0, None).into_iter().map(|r| (r.name, r.precision)).collect();
    assert_eq!(rows, [("Rebuilt".to_string(), "month".to_string())]);
}
