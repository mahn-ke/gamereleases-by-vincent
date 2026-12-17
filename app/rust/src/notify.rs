// notify.js + the mail half of release-mail.js: "releasing tomorrow" mails at 00:00 Europe/Berlin.
// Each (user, game, day) is mailed at most once, so catch-up runs after downtime or failures are safe.

use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::sync::Arc;
use std::time::Duration;

use crate::assets::{MAIL_LOGO, MAIL_NO_COVER, MAIL_PLATFORMS};
use crate::clock::{now_ms, now_s};
use crate::config::{Config, Smtp};
use crate::db::{Db, Recipient};
use crate::feeds::unsubscribe_url;
use crate::i18n::{A, translator};
use crate::mail::{host_of, render_release_mail};
use crate::sync::Sync;
use crate::timeutil::{add_days, day_in_berlin, next_midnight_berlin};

pub struct InlineImage {
    pub cid: &'static str,
    pub filename: &'static str,
    pub bytes: &'static [u8],
}

pub struct Mail {
    pub subject: String,
    pub text: String,
    pub html: String,
    pub attachments: Vec<InlineImage>,
    /// RFC 8058 one-click unsubscribe target
    pub unsubscribe: Option<String>,
}

/// composeMail()
pub fn compose_mail(recipient: &Recipient, day: &str, base_url: &str, unsubscribe: Option<&str>, locale: &str) -> Mail {
    let t = translator(locale);
    let date = t.long_date(day);
    let count = recipient.games.len();
    let subject = if count == 1 { t.t("mailSubjectOne", &[A::S(&recipient.games[0].name)]) } else { t.t("mailSubjectMany", &[A::I(count as i64)]) };
    let mut lines = vec![format!("{} {date}:", t.s("mailReleasingTomorrow")), String::new()];
    for game in &recipient.games {
        let platforms = if game.platforms.is_empty() { String::new() } else { format!(" ({})", game.platforms.join(" / ")) };
        let url = if game.url.is_empty() { String::new() } else { format!("\n  {}", game.url) };
        lines.push(format!("- {}{platforms}{url}", game.name));
    }
    lines.push(String::new());
    lines.push(format!("{}: {base_url}/reminders", t.s("mailManage")));
    lines.push(String::new());
    lines.push(t.s("mailWhy").replace("{site}", host_of(base_url)));
    if let Some(url) = unsubscribe {
        lines.push(format!("{}: {url}", t.s("unsubscribe")));
    }
    let html = render_release_mail(&recipient.games, day, base_url, unsubscribe.unwrap_or(""), locale);
    let mut attachments = vec![
        InlineImage { cid: "logo@gamereleases", filename: "icon-64.png", bytes: MAIL_LOGO },
        InlineImage { cid: "platforms@gamereleases", filename: "platforms.png", bytes: MAIL_PLATFORMS },
    ];
    if recipient.games.iter().any(|g| g.cover.is_empty()) {
        attachments.push(InlineImage { cid: "no-cover@gamereleases", filename: "no-cover.png", bytes: MAIL_NO_COVER });
    }
    Mail { subject, text: lines.join("\n"), html, attachments, unsubscribe: unsubscribe.map(str::to_string) }
}

/// The mail as sent: multipart/alternative of the text and a multipart/related of the HTML with its
/// inline PNG icons (as nodemailer builds it)
pub fn build_message(from: &str, to: &str, mail: &Mail) -> Result<Message, String> {
    let from: Mailbox = from.parse().map_err(|e| format!("Invalid SMTP_FROM: {e}"))?;
    let to: Mailbox = to.parse().map_err(|e| format!("Invalid recipient address: {e}"))?;
    let mut related = MultiPart::related().singlepart(SinglePart::html(mail.html.clone()));
    for image in &mail.attachments {
        related = related.singlepart(Attachment::new_inline_with_name(image.cid.to_string(), image.filename.to_string()).body(image.bytes.to_vec(), ContentType::parse("image/png").unwrap()));
    }
    let mut builder = Message::builder().from(from).to(to).subject(mail.subject.clone());
    if let Some(url) = &mail.unsubscribe {
        builder = builder
            .raw_header(HeaderValue::new(HeaderName::new_from_ascii_str("List-Unsubscribe"), format!("<{url}>")))
            .raw_header(HeaderValue::new(HeaderName::new_from_ascii_str("List-Unsubscribe-Post"), "List-Unsubscribe=One-Click".to_string()));
    }
    builder
        .multipart(MultiPart::alternative().singlepart(SinglePart::plain(mail.text.clone())).multipart(related))
        .map_err(|e| e.to_string())
}

/// createTransport(): None without SMTP_HOST / SMTP_FROM
pub fn create_transport(smtp: &Smtp) -> Option<AsyncSmtpTransport<Tokio1Executor>> {
    if smtp.host.is_empty() || smtp.from.is_empty() {
        return None;
    }
    let tls = || TlsParameters::new(smtp.host.clone()).expect("TLS parameters");
    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(smtp.host.clone()).port(smtp.port).timeout(Some(Duration::from_secs(60)));
    builder = match smtp.security.as_str() {
        "force_tls" => builder.tls(Tls::Wrapper(tls())),
        "starttls" => builder.tls(Tls::Required(tls())),
        _ => builder.tls(Tls::None),
    };
    if !smtp.username.is_empty() {
        builder = builder.credentials(Credentials::new(smtp.username.clone(), smtp.password.clone()));
    }
    Some(builder.build())
}

#[derive(Debug, Default, PartialEq)]
pub struct RunResult {
    pub sent: usize,
    pub failed: usize,
}

pub struct Notifier {
    db: Arc<Db>,
    transport: Option<AsyncSmtpTransport<Tokio1Executor>>,
    sync: Option<Arc<Sync>>,
    config: Config,
    run_lock: tokio::sync::Mutex<()>,
}

impl Notifier {
    pub fn new(db: Arc<Db>, sync: Option<Arc<Sync>>, config: Config) -> Notifier {
        Notifier { transport: create_transport(&config.smtp), db, sync, config, run_lock: tokio::sync::Mutex::new(()) }
    }

    pub async fn run(&self) -> RunResult {
        let _guard = self.run_lock.lock().await;
        let today = day_in_berlin(now_s());
        let Some(transport) = &self.transport else {
            eprintln!("Release mails skipped: SMTP_HOST / SMTP_FROM are not set");
            return RunResult::default();
        };
        if let Some(sync) = &self.sync
            && let Err(error) = sync.refresh_tracked().await
        {
            eprintln!("Refreshing tracked games before mailing failed; using cached dates: {error}");
        }
        let day = add_days(&today, 1);
        let mut result = RunResult::default();
        let recipients = self.db.get().pending_notifications(&day);
        for recipient in recipients {
            let salt = self.db.get().unsubscribe_salt();
            let link = unsubscribe_url(&self.config.base_url, &salt, &recipient.username, &recipient.email);
            let locale = if recipient.locale.is_empty() { self.config.default_user_locale.clone() } else { recipient.locale.clone() };
            let mail = compose_mail(&recipient, &day, &self.config.base_url, (!link.is_empty()).then_some(link.as_str()), &locale);
            let sent = match build_message(&self.config.smtp.from, &recipient.email, &mail) {
                Ok(message) => transport.send(message).await.map(|_| ()).map_err(|e| e.to_string()),
                Err(error) => Err(error),
            };
            match sent {
                Ok(()) => {
                    let ids: Vec<i64> = recipient.games.iter().map(|g| g.id).collect();
                    self.db.get().mark_notified(recipient.user_id, &ids, &day);
                    result.sent += 1;
                }
                Err(error) => {
                    result.failed += 1;
                    eprintln!("Release mail to user {} failed: {error}", recipient.username);
                }
            }
        }
        if result.failed == 0 {
            self.db.get().set_meta("last_notify_day", &today);
        }
        if result.sent > 0 || result.failed > 0 {
            println!("Release mails for {day}: {} sent, {} failed", result.sent, result.failed);
        }
        result
    }

    pub async fn run_if_due(&self) -> Option<RunResult> {
        let today = day_in_berlin(now_s());
        if self.db.get().get_meta("last_notify_day").as_deref() == Some(today.as_str()) {
            return None;
        }
        Some(self.run().await)
    }

    /// At startup, a second after every Berlin midnight, and every 15 minutes as a retry
    pub fn start(self: &Arc<Self>) -> Vec<tokio::task::JoinHandle<()>> {
        let notifier = self.clone();
        let midnight = tokio::spawn(async move {
            notifier.run_if_due().await;
            loop {
                let delay = (next_midnight_berlin(now_ms()) - now_ms() + 1000).max(1000) as u64;
                tokio::time::sleep(Duration::from_millis(delay)).await;
                notifier.run_if_due().await;
            }
        });
        let notifier = self.clone();
        let retry = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15 * 60)).await;
                notifier.run_if_due().await;
            }
        });
        vec![midnight, retry]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::MailGame;

    fn recipient(games: Vec<MailGame>) -> Recipient {
        Recipient { user_id: 1, email: "user001@example.test".into(), username: "user001".into(), locale: String::new(), games }
    }

    fn game(id: i64, name: &str, cover: &str) -> MailGame {
        MailGame { id, name: name.into(), url: format!("https://www.igdb.com/games/{id}"), cover: cover.into(), platforms: vec!["PC".into(), "Switch".into()] }
    }

    #[test]
    fn mail_html_escapes_game_names_and_uses_cid_icons() {
        let mail = compose_mail(&recipient(vec![game(1, "<b>Bold</b> & Co", "co1")]), "2026-11-14", "https://gamereleases.example.test", Some("https://gamereleases.example.test/unsubscribe/user001/tok"), "en");
        assert!(mail.html.contains("&lt;b&gt;Bold&lt;/b&gt; &amp; Co"));
        assert!(!mail.html.contains("<b>Bold"));
        assert_eq!(mail.subject, "Out tomorrow: <b>Bold</b> & Co");
        assert!(mail.html.contains("cid:logo@gamereleases") && mail.html.contains("cid:platforms@gamereleases"));
        assert_eq!(mail.attachments.len(), 2, "no placeholder needed when every game has a cover");
        assert!(mail.text.starts_with("Releasing tomorrow, Saturday, November 14, 2026:") || mail.text.contains("November 14, 2026"));
        assert!(mail.text.ends_with("Unsubscribe: https://gamereleases.example.test/unsubscribe/user001/tok"));
    }

    #[test]
    fn several_games_use_a_plural_subject_and_the_no_cover_placeholder() {
        let mail = compose_mail(&recipient(vec![game(1, "A", "co1"), game(2, "B", "")]), "2026-11-14", "https://gamereleases.example.test", None, "de");
        assert_eq!(mail.subject, "Erscheinen morgen: 2 deiner gemerkten Spiele");
        assert_eq!(mail.attachments.len(), 3);
        assert!(mail.html.contains("cid:no-cover@gamereleases"));
        assert!(mail.unsubscribe.is_none());
    }

    #[test]
    fn messages_carry_one_click_unsubscribe_headers() {
        let mail = compose_mail(&recipient(vec![game(1, "A", "co1")]), "2026-11-14", "https://gamereleases.example.test", Some("https://gamereleases.example.test/unsubscribe/user001/tok"), "en");
        let message = build_message("Game releases <releases@example.test>", "user001@example.test", &mail).unwrap();
        let raw = String::from_utf8(message.formatted()).unwrap();
        assert!(raw.contains("List-Unsubscribe: <https://gamereleases.example.test/unsubscribe/user001/tok>"));
        assert!(raw.contains("List-Unsubscribe-Post: List-Unsubscribe=One-Click"));
        assert!(raw.contains("multipart/alternative") && raw.contains("multipart/related"));
        assert!(raw.contains("Content-ID: <logo@gamereleases>"));
    }
}
