// test/notify.test.js: release mails through a real SMTP conversation with a local sink

mod common;

use common::*;
use gamereleases::clock;
use gamereleases::db::{MailGame, Recipient};
use gamereleases::igdb::Igdb;
use gamereleases::notify::{Notifier, RunResult, compose_mail};
use gamereleases::sync::Sync;
use regex::Regex;
use std::sync::Arc;

static CLOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 2026-11-13 00:00:30 in Berlin (CET) is 2026-11-12 23:00:30 UTC
async fn at_midnight_before_nov14() -> tokio::sync::MutexGuard<'static, ()> {
    let guard = CLOCK.lock().await;
    clock::freeze(Some(ms("2026-11-12T23:00:30Z")));
    guard
}

fn result(sent: usize, failed: usize) -> RunResult {
    RunResult { sent, failed }
}

fn mail_to<'a>(mails: &'a [Received], to: &str) -> &'a Received {
    mails.iter().find(|m| m.to == to).unwrap_or_else(|| panic!("no mail to {to}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn mails_each_user_once_about_tracked_games_releasing_tomorrow_berlin() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    let store = seeded.store();
    store.set_reminder(seeded.alice.id, 1, true);
    store.set_reminder(seeded.alice.id, 2, true);
    store.set_reminder(seeded.alice.id, 3, true); // releases the day after tomorrow
    store.set_reminder(seeded.bob.id, 2, true);
    drop(store);
    let sink = smtp_sink(vec![]).await;
    let notifier = Notifier::new(seeded.db.clone(), None, smtp_config(seeded.dir.path(), sink.port));

    assert_eq!(notifier.run_if_due().await, Some(result(2, 0)));
    let mails = sink.received.lock().unwrap().clone();
    assert_eq!(mails.len(), 2);
    let to_alice = mail_to(&mails, "alice@example.test");
    assert_eq!(to_alice.header("From").as_deref(), Some("releases@example.test"));
    assert_eq!(to_alice.header("Subject").as_deref(), Some("Out tomorrow: 2 games you're tracking"));
    let text = to_alice.part("text/plain").unwrap();
    assert!(text.contains("Releasing tomorrow, Saturday, November 14, 2026:"), "{text}");
    assert!(text.contains("Ova Magica (PlayStation 5 / Xbox Series X)"));
    assert!(!text.contains("Remastered"));
    assert_eq!(mail_to(&mails, "bob@example.test").header("Subject").as_deref(), Some("Out tomorrow: Warhammer Survivors"));

    // Same Berlin day: not due again; forced rerun finds nothing new
    assert_eq!(notifier.run_if_due().await, None);
    assert_eq!(notifier.run().await, result(0, 0));
    assert_eq!(sink.received.lock().unwrap().len(), 2);
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_mail_is_retried_later_without_resending_successful_ones() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    seeded.store().set_reminder(seeded.alice.id, 1, true);
    seeded.store().set_reminder(seeded.bob.id, 2, true);
    let flaky = smtp_sink(vec!["bob@example.test".into()]).await;
    let notifier = Notifier::new(seeded.db.clone(), None, smtp_config(seeded.dir.path(), flaky.port));
    assert_eq!(notifier.run_if_due().await, Some(result(1, 1)));
    assert_eq!(seeded.store().get_meta("last_notify_day"), None);

    let healthy = smtp_sink(vec![]).await;
    let notifier = Notifier::new(seeded.db.clone(), None, smtp_config(seeded.dir.path(), healthy.port));
    assert_eq!(notifier.run_if_due().await, Some(result(1, 0)));
    assert_eq!(healthy.received.lock().unwrap().iter().map(|m| m.to.clone()).collect::<Vec<_>>(), ["bob@example.test"]);
    assert_eq!(seeded.store().get_meta("last_notify_day").as_deref(), Some("2026-11-13"));
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn refreshes_tracked_games_before_mailing_and_tolerates_igdb_failures() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    seeded.store().set_reminder(seeded.alice.id, 1, true);
    let refreshed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = refreshed.clone();
    let base = serve(handler(move |path, _| {
        if path.starts_with("/token") {
            return token_reply();
        }
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        (503, "{}".into())
    }))
    .await;
    let config = smtp_config(seeded.dir.path(), 0);
    let igdb = Arc::new(Igdb::new(igdb_config(&base), gamereleases::http_client()));
    let sync = Arc::new(Sync::new(seeded.db.clone(), igdb, config.clone(), None));
    let sink = smtp_sink(vec![]).await;
    let notifier = Notifier::new(seeded.db.clone(), Some(sync), smtp_config(seeded.dir.path(), sink.port));
    notifier.run().await;
    assert_eq!(refreshed.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(sink.received.lock().unwrap().len(), 1);
    clock::freeze(None);
}

fn recipient(games: Vec<MailGame>) -> Recipient {
    Recipient { games, ..Recipient::default() }
}

#[test]
fn mail_html_escapes_game_names() {
    let game = MailGame { id: 3, name: "<script>x</script>".into(), url: "https://x.test/?a=1&b=\"2\"".into(), cover: String::new(), platforms: vec!["Switch".into()] };
    let mail = compose_mail(&recipient(vec![game]), "2026-11-15", "https://gamereleases.example.test", None, "en");
    assert!(!mail.html.contains("<script>"));
    assert!(mail.html.contains("&lt;script&gt;x&lt;/script&gt;"));
    assert!(mail.html.contains(r#"href="https://x.test/?a=1&amp;b=&quot;2&quot;""#));
}

#[tokio::test(flavor = "multi_thread")]
async fn users_who_switched_release_mails_off_are_skipped() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    let store = seeded.store();
    store.set_reminder(seeded.alice.id, 1, true);
    store.set_reminder(seeded.bob.id, 2, true);
    store.set_email_notifications(seeded.alice.id, false);
    drop(store);
    let sink = smtp_sink(vec![]).await;
    let notifier = Notifier::new(seeded.db.clone(), None, smtp_config(seeded.dir.path(), sink.port));
    assert_eq!(notifier.run().await, result(1, 0));
    assert_eq!(sink.received.lock().unwrap().iter().map(|m| m.to.clone()).collect::<Vec<_>>(), ["bob@example.test"]);
    clock::freeze(None);
}

fn sample_game() -> MailGame {
    MailGame { id: 1, name: "Starfall Saga".into(), url: "https://www.igdb.com/games/starfall-saga".into(), cover: "co5".into(), platforms: vec!["PC".into(), "Switch".into()] }
}

fn themed_mail(games: Vec<MailGame>) -> gamereleases::notify::Mail {
    compose_mail(&recipient(games), "2026-11-14", "https://gamereleases.example.test", None, "en")
}

fn matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).unwrap().is_match(text)
}

#[test]
fn mail_html_is_a_themed_card_layout_with_cover_headline_day_and_reminders_button() {
    let mail = themed_mail(vec![sample_game()]);
    let html = &mail.html;
    assert!(html.contains(r#"<meta name="color-scheme" content="dark">"#));
    assert!(matches(r#"<img src="cid:logo@gamereleases"[^>]*alt="gamereleases""#, html));
    assert!(html.contains(">Upcoming game</h1>"));
    assert!(matches(r#"<img src="https://images\.igdb\.com/igdb/image/upload/t_cover_big/co5\.jpg"[^>]*alt="Starfall Saga cover""#, html));
    assert!(matches(r#"<a href="https://www\.igdb\.com/games/starfall-saga"[^>]*>Starfall Saga</a>"#, html));
    assert!(html.contains("PC / Switch"));
    assert!(matches(r"Releasing tomorrow, <strong[^>]*>Saturday, November 14, 2026</strong>", html));
    assert!(!html.contains("Releases tomorrow ·"), "the day is only in the headline");
    assert!(matches(r#"<a href="https://gamereleases\.example\.test/reminders"[^>]*>Manage your reminders</a>"#, html));
    assert!(matches(r#"<v:roundrect[^>]*href="https://gamereleases\.example\.test/reminders""#, html));
    assert!(matches(r"display:none[^>]*>Starfall Saga releases tomorrow, Saturday, November 14, 2026\.", html));
    // Plain-text alternative stays
    assert!(mail.text.contains("Starfall Saga (PC / Switch)"));
}

#[test]
fn mail_embeds_its_icons_as_inline_cid_attachments() {
    let mail = themed_mail(vec![sample_game()]);
    assert_eq!(mail.attachments.iter().map(|a| a.cid).collect::<Vec<_>>(), ["logo@gamereleases", "platforms@gamereleases"]);
    for attachment in &mail.attachments {
        assert_eq!(&attachment.bytes[1..4], b"PNG");
        assert!(mail.html.contains(&format!("src=\"cid:{}\"", attachment.cid)));
    }
    // Sent as inline image/png parts
    let message = gamereleases::notify::build_message("releases@example.test", "user001@example.test", &mail).unwrap();
    let raw = String::from_utf8(message.formatted()).unwrap();
    assert_eq!(raw.matches("Content-Type: image/png").count(), 2);
    assert_eq!(raw.matches("Content-Disposition: inline").count(), 2);
}

#[test]
fn mail_with_several_games_uses_a_plural_headline_and_a_placeholder_for_missing_covers() {
    let harbor = MailGame { id: 2, name: "Harbor Lights".into(), ..MailGame::default() };
    let mail = themed_mail(vec![sample_game(), harbor]);
    let html = &mail.html;
    assert!(html.contains(">Upcoming games</h1>"));
    assert!(matches(r"display:none[^>]*>2 games you&#39;re tracking release tomorrow", html));
    assert!(html.contains(r#"src="cid:no-cover@gamereleases""#));
    assert!(html.contains("No image"));
    assert!(html.contains("Platforms TBA"));
    assert!(mail.attachments.iter().any(|a| a.cid == "no-cover@gamereleases"));
    assert_eq!(html.matches("images.igdb.com").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn mails_carry_an_unsubscribe_link_and_one_click_headers() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    seeded.store().set_reminder(seeded.alice.id, 1, true);
    let sink = smtp_sink(vec![]).await;
    Notifier::new(seeded.db.clone(), None, smtp_config(seeded.dir.path(), sink.port)).run().await;
    let mail = sink.received.lock().unwrap()[0].clone();
    let header = mail.header("List-Unsubscribe").unwrap();
    let url = header.trim_start_matches('<').trim_end_matches('>').to_string();
    assert!(matches(r"^https://gamereleases\.example\.test/unsubscribe/alice/[\w-]{43}$", &url), "{url}");
    assert_eq!(mail.header("List-Unsubscribe-Post").as_deref(), Some("List-Unsubscribe=One-Click"));
    let html = mail.part("text/html").unwrap();
    assert!(matches(r#"You get this email because you set a reminder on <a href="https://gamereleases\.example\.test"[^>]*>gamereleases\.example\.test</a>\."#, &html));
    assert!(html.contains(&format!("<a href=\"{url}\"")) && html.contains("Unsubscribe</a>"));
    assert!(mail.part("text/plain").unwrap().trim_end().ends_with(&format!("Unsubscribe: {url}")));
    clock::freeze(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn mails_follow_the_recipient_language_falling_back_to_the_configured_default() {
    let _clock = at_midnight_before_nov14().await;
    let seeded = seeded();
    let store = seeded.store();
    store.upsert_user("sub-alice", "alice", Some("alice@example.test"), None, Some("en"));
    store.set_reminder(seeded.alice.id, 1, true);
    store.set_reminder(seeded.bob.id, 2, true);
    drop(store);
    let sink = smtp_sink(vec![]).await;
    let mut config = smtp_config(seeded.dir.path(), sink.port);
    config.default_user_locale = "de".into();
    Notifier::new(seeded.db.clone(), None, config).run().await;
    let mails = sink.received.lock().unwrap().clone();
    assert_eq!(mail_to(&mails, "alice@example.test").header("Subject").as_deref(), Some("Out tomorrow: Ova Magica"));
    let to_bob = mail_to(&mails, "bob@example.test");
    assert_eq!(to_bob.header("Subject").as_deref(), Some("Erscheint morgen: Warhammer Survivors"));
    let html = to_bob.part("text/html").unwrap();
    assert!(html.contains(r#"<html lang="de""#));
    assert!(html.contains(">Bald erhältlich</h1>"));
    assert!(matches(r"Erscheint morgen, <strong[^>]*>Samstag, 14\. November 2026</strong>", &html));
    assert!(html.contains(">Erinnerungen verwalten<"));
    assert!(matches(r"Du bekommst diese Mail, weil du auf <a[^>]*>gamereleases\.example\.test</a> eine Erinnerung gesetzt hast\.", &html));
    assert!(html.contains(">Abbestellen</a>"));
    let text = to_bob.part("text/plain").unwrap();
    assert!(text.starts_with("Erscheint morgen, Samstag, 14. November 2026:"), "{text}");
    assert!(text.contains("Abbestellen: https://gamereleases.example.test/unsubscribe/bob/"));
    clock::freeze(None);
}
