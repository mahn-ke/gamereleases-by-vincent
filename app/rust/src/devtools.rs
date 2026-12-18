// Developer commands of the binary (formerly dev/seed.js and app/scripts/mail-preview.js):
//   gamereleases dev-seed <data dir>                     offline fixtures for dev/start.sh
//   gamereleases mail-preview [out dir] [--smtp host:port]  sample release mails for visual checks

use base64::Engine;
use serde_json::json;

use crate::clock::{now_iso, now_s};
use crate::db::{Db, MailGame, NewEvent, NewGame, NewRelease, Recipient};
use crate::events::order_event_games;
use crate::html::encode_uri_component;
use crate::notify::compose_mail;
use crate::timeutil::{add_days, day_in_berlin};

// Sample modal details for every game: summary, links, one trailer (Blender's freely licensed
// "Big Buck Bunny") and eight drawn placeholder screenshots; real media only comes from IGDB
const SAMPLE_VIDEO: &str = "aqz-KE-bpKQ";

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn screenshot(name: &str, n: usize) -> String {
    let hue = (n * 41 + name.encode_utf16().count() * 17) % 360;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720" viewBox="0 0 1280 720">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl({hue},70%,45%)"/><stop offset="1" stop-color="hsl({},65%,22%)"/></linearGradient></defs>
<rect width="1280" height="720" fill="url(#g)"/><circle cx="{}" cy="{}" r="{}" fill="rgba(255,255,255,.12)"/>
<text x="64" y="640" font-family="system-ui,sans-serif" font-size="56" font-weight="700" fill="#fff">{}</text>
<text x="64" y="690" font-family="system-ui,sans-serif" font-size="30" fill="rgba(255,255,255,.8)">Sample screenshot {n} of 8</text></svg>"##,
        (hue + 70) % 360,
        200 + n * 120,
        180 + (n % 3) * 140,
        90 + n * 12,
        xml(name)
    );
    format!("data:image/svg+xml;charset=utf-8,{}", encode_uri_component(&svg))
}

fn seed_details(db: &std::sync::Arc<Db>) {
    let store = db.get();
    let ids = store.search_local("", 1000);
    for game in store.games_by_ids(&ids, 0, "0000-00-00") {
        let images: Vec<String> = (1..=8).map(|n| screenshot(&game.name, n)).collect();
        store.save_game_details(
            game.id,
            &json!({
                "summary": format!("Sample summary for {}, used to preview the game modal without IGDB access.", game.name),
                "videos": [{ "videoId": SAMPLE_VIDEO, "name": "Sample trailer (Big Buck Bunny, Blender Foundation)" }],
                "images": images,
                "websites": ["https://store.steampowered.com/app/0/", "https://www.xbox.com/games/store/example", "https://store.playstation.com/concept/0",
                    "https://discord.gg/example", "https://www.youtube.com/@example", "https://example.com/", "https://example.com/presskit"],
            }),
        );
    }
}

/// (day, platform, precision)
type SeedRelease = (String, String, String);

fn event(id: i64, name: &str, slug: &str, start: i64, end: Option<i64>, now: i64) -> NewEvent {
    NewEvent { id, name: name.into(), slug: slug.into(), start_time: Some(start), end_time: end, updated_at: Some(now), ..NewEvent::default() }
}

/// Offline fixture data: a few games, The Game Awards 2026 (stored in scrambled order to show the
/// curated airing order), a showcase that is live right now and an upcoming one, plus the two test
/// users of the local mock SSO with reminders. Fixture IDs are fake, so this uses its own data directory.
pub fn dev_seed(dir: &std::path::Path) -> Result<(), String> {
    let db = Db::open(dir).map_err(|e| e.to_string())?;
    let today = day_in_berlin(now_s());
    let now = now_s();
    let live = event(9000002, "Xbox Games Showcase (fixture, live now)", "xbox-games-showcase-fixture", now - 600, Some(now + 7200), now);
    if db.get().get_meta("fixtures_seeded").is_some() {
        seed_details(&db);
        // Keep the live showcase live on every start
        db.get().upsert_event(&live);
        println!("Fixtures already in {}", dir.display());
        return Ok(());
    }
    let day = |offset: i64| add_days(&today, offset);
    let r = |offset: i64, platform: &str, precision: &str| (day(offset), platform.to_string(), precision.to_string());
    let tga: Vec<(&str, Vec<SeedRelease>)> = vec![
        ("Ace Attorney: Next Chapter", vec![]),
        ("Sundown", vec![r(140, "PC", "day")]),
        ("The Witcher IV", vec![r(400, "PC", "year"), r(400, "PlayStation 5", "year")]),
        ("C2135", vec![]),
        ("Veera", vec![r(90, "PC", "quarter"), r(90, "Switch 2", "quarter")]),
        ("BioShock: Memento Mori", vec![]),
        ("BioShock", vec![r(700, "PC", "year")]),
        ("It Takes Another Two", vec![r(1, "PC", "day"), r(1, "PlayStation 5", "day"), r(1, "Xbox Series X", "day")]),
        ("Besiege Together", vec![r(30, "PC", "day")]),
        ("Injustice 3", vec![r(200, "PlayStation 5", "month")]),
        ("Kingdom Hearts IV", vec![]),
        ("Project Sanguis", vec![]),
        ("Star Wars: Knights of the Old Republic Remake", vec![]),
        ("Warrants: A Ready or Not Story", vec![]),
    ];
    let extra: Vec<(&str, Vec<SeedRelease>)> = vec![
        ("Fixture Racer", vec![r(1, "PC", "day"), r(1, "Switch", "day")]),
        ("Fixture Farm Story", vec![r(3, "Switch", "day")]),
        ("Fixture Space Tactics", vec![r(10, "PC", "day")]),
    ];
    let games: Vec<NewGame> = tga
        .iter()
        .chain(extra.iter())
        .enumerate()
        .map(|(i, (name, releases))| NewGame {
            id: 9000100 + i as i64,
            name: name.to_string(),
            hypes: 10,
            releases: releases.iter().map(|(day, platform, precision)| NewRelease { day: day.clone(), platform: platform.clone(), precision: precision.clone() }).collect(),
            ..NewGame::default()
        })
        .collect();
    let store = db.get();
    store.upsert_games(&games);
    let id_of = |name: &str| games.iter().find(|g| g.name == name).unwrap().id;
    let names = games.iter().map(|g| (g.id, g.name.clone())).collect();

    let tga_start = chrono::DateTime::parse_from_rfc3339("2026-12-11T00:30:00Z").unwrap().timestamp();
    store.upsert_event(&event(9000001, "The Game Awards 2026", "the-game-awards-2026", tga_start, Some(tga_start + 4 * 3600), now));
    let tga_ids: Vec<i64> = tga.iter().map(|(name, _)| id_of(name)).collect();
    let order: Vec<(i64, Option<String>)> = order_event_games("The Game Awards 2026", &tga_ids, &[], &names).into_iter().map(|e| (e.game_id, e.video_id)).collect();
    store.set_event_games(9000001, &order);
    store.upsert_event(&live);
    store.set_event_games(9000002, &[(id_of("Fixture Space Tactics"), None), (id_of("Fixture Racer"), None)]);
    store.upsert_event(&event(9000003, "Nintendo Direct (fixture)", "nintendo-direct-fixture", now + 60 * 86400, Some(now + 60 * 86400 + 3600), now));
    // Not a showcase: filtered out of the events list
    store.upsert_event(&event(9000004, "Tokyo Game Show (fixture)", "tokyo-game-show-fixture", now + 90 * 86400, None, now));

    // Test users; `sub` matches what the local mock SSO issues, so signing in reuses them
    let alice = store.upsert_user("alice", "alice", Some("alice@example.test"), Some("Alice Example"), Some("en"));
    let bob = store.upsert_user("bob", "bob", Some("bob@example.test"), Some("Bob Example"), None);
    for name in ["It Takes Another Two", "Veera", "Fixture Racer", "The Witcher IV"] {
        store.set_reminder(alice.id, id_of(name), true);
    }
    for name in ["It Takes Another Two", "Sundown", "Fixture Farm Story", "Kingdom Hearts IV", "Injustice 3", "BioShock: Memento Mori"] {
        store.set_reminder(bob.id, id_of(name), true);
    }
    store.set_meta("last_sync", &now_iso());
    store.set_meta("last_event_sync", &now_iso());
    store.set_meta("fixtures_seeded", "1");
    drop(store);
    seed_details(&db);
    println!("Seeded fixtures into {}", dir.display());
    Ok(())
}

/// Sample "releasing tomorrow" mails: <name>.html (CID images as data: URIs, for a browser),
/// <name>.no-style.html (without <style> blocks, like clients that drop head styles) and <name>.txt;
/// with `smtp` ("host:port") also sent, unauthenticated and unencrypted (e.g. to Mailpit).
/// Sample data is made up; covers are real IGDB images so the layout is realistic.
pub async fn mail_preview(out_dir: &std::path::Path, smtp: Option<&str>) -> Result<(), String> {
    use lettre::AsyncTransport;
    let game = |id: i64, name: &str, url: Option<&str>, platforms: &[&str], cover: &str| MailGame {
        id,
        name: name.into(),
        url: url.unwrap_or("").into(),
        cover: cover.into(),
        platforms: platforms.iter().map(|p| p.to_string()).collect(),
    };
    let samples = [
        ("single", vec![game(1, "Starfall Saga", Some("https://www.igdb.com/games/starfall-saga"), &["PC", "PlayStation 5", "Xbox Series X"], "co1wyy")]),
        (
            "multiple",
            vec![
                game(2, "Harbor Lights", Some("https://www.igdb.com/games/harbor-lights"), &["Switch"], "co2lbd"),
                game(3, "Chronicles of the Very Long Title: Definitive Anniversary Edition", Some("https://www.igdb.com/games/chronicles"), &["PC", "PlayStation 5", "Xbox Series X", "Switch 2", "Mac"], "co670h"),
                game(4, "Unboxed Indie <Demo> & Friends", None, &[], ""),
            ],
        ),
    ];
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let transport = smtp.map(|s| {
        let (host, port) = s.split_once(':').unwrap_or((s, "25"));
        lettre::AsyncSmtpTransport::<lettre::Tokio1Executor>::builder_dangerous(host).port(port.parse().unwrap_or(25)).build()
    });
    let styles = regex::Regex::new(r"(?s)<style.*?</style>").unwrap();
    for (name, games) in samples {
        let recipient = Recipient { games, ..Recipient::default() };
        let mail = compose_mail(&recipient, "2026-11-14", "https://gamereleases.example.test", None, "en");
        let mut html = mail.html.clone();
        for image in &mail.attachments {
            html = html.replace(&format!("cid:{}", image.cid), &format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(image.bytes)));
        }
        let path = |suffix: &str| out_dir.join(format!("{name}{suffix}"));
        std::fs::write(path(".html"), &html).map_err(|e| e.to_string())?;
        std::fs::write(path(".no-style.html"), styles.replace_all(&html, "").as_bytes()).map_err(|e| e.to_string())?;
        std::fs::write(path(".txt"), format!("Subject: {}\n\n{}\n", mail.subject, mail.text)).map_err(|e| e.to_string())?;
        if let Some(t) = &transport {
            let message = crate::notify::build_message("gamereleases <releases@example.test>", &format!("{name}@example.test"), &mail)?;
            t.send(message).await.map_err(|e| e.to_string())?;
        }
        println!("{name}: {}{}", path(".html").display(), smtp.map(|s| format!(" (sent via {s})")).unwrap_or_default());
    }
    Ok(())
}
