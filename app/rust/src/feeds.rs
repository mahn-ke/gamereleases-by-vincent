// ics.js (ical-generator output for all-day events), unsubscribe.js and links.js

use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use regex::Regex;
use sha2::Sha256;
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::db::Game;
use crate::html::encode_uri_component;
use crate::mail::host_of;

fn ics_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' | ';' | ',' => {
                out.push('\\');
                out.push(c);
            }
            '\r' => {
                out.push_str("\\n");
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// Lines longer than 74 octets continue on "\r\n " (never inside a character)
fn fold_lines(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    for (i, line) in input.split("\r\n").enumerate() {
        if i > 0 {
            out.push_str("\r\n");
        }
        if line.len() <= 74 {
            out.push_str(line);
            continue;
        }
        let mut octets = 0;
        for c in line.chars() {
            let size = c.len_utf8();
            octets += size;
            if octets > 74 {
                out.push_str("\r\n ");
                octets = size;
            }
            out.push(c);
        }
    }
    out
}

pub fn build_calendar(entries: &[Game], username: &str, base_url: &str, now: i64) -> String {
    let host = host_of(base_url);
    let stamp = chrono::DateTime::from_timestamp(now, 0).unwrap().format("%Y%m%dT%H%M%SZ").to_string();
    let name = format!("Game releases ({username})");
    let mut s = String::with_capacity(256 + entries.len() * 300);
    s.push_str("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    s.push_str(&format!("PRODID:-//{host}//gamereleases//EN\r\n"));
    s.push_str(&format!("NAME:{name}\r\nX-WR-CALNAME:{name}\r\n"));
    s.push_str("REFRESH-INTERVAL;VALUE=DURATION:PT6H\r\nX-PUBLISHED-TTL:PT6H\r\n");
    for e in entries {
        let platforms = e.platforms.join(" / ");
        let summary = if platforms.is_empty() { e.name.clone() } else { format!("{} ({})", e.name, platforms) };
        s.push_str(&format!("BEGIN:VEVENT\r\nUID:{}-{}@{}\r\nSEQUENCE:0\r\n", e.id, e.day, host));
        s.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        s.push_str(&format!("DTSTART;VALUE=DATE:{}\r\n", e.day.replace('-', "")));
        s.push_str("X-MICROSOFT-CDO-ALLDAYEVENT:TRUE\r\nX-MICROSOFT-MSNCALENDAR-ALLDAYEVENT:TRUE\r\n");
        s.push_str(&format!("SUMMARY:{}\r\n", ics_escape(&summary)));
        if !e.url.is_empty() {
            let url = ics_escape(&e.url);
            s.push_str(&format!("DESCRIPTION:{url}\r\nURL;VALUE=URI:{url}\r\n"));
        }
        s.push_str("END:VEVENT\r\n");
    }
    s.push_str("END:VCALENDAR");
    fold_lines(&s)
}

pub fn unsubscribe_token(salt: &str, email: &str) -> String {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(salt.as_bytes()).unwrap();
    mac.update(email.trim().to_lowercase().as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

pub fn unsubscribe_url(base_url: &str, salt: &str, username: &str, email: &str) -> String {
    if email.is_empty() {
        return String::new();
    }
    format!("{}/unsubscribe/{}/{}", base_url, encode_uri_component(username), unsubscribe_token(salt, email))
}

// links.js ---------------------------------------------------------------------------------

struct LinkKind {
    kind: &'static str,
    group: &'static str,
    label: &'static str,
    hosts: &'static [&'static str],
}

const KINDS: &[LinkKind] = &[
    LinkKind { kind: "steam", group: "store", label: "Steam", hosts: &["store.steampowered.com", "steamcommunity.com"] },
    LinkKind { kind: "xbox", group: "store", label: "Xbox", hosts: &["xbox.com", "microsoft.com"] },
    LinkKind { kind: "playstation", group: "store", label: "PlayStation", hosts: &["store.playstation.com", "playstation.com"] },
    LinkKind { kind: "nintendo", group: "store", label: "Nintendo", hosts: &["nintendo.com", "nintendo.de", "nintendo.co.uk", "nintendo.co.jp"] },
    LinkKind { kind: "epic", group: "store", label: "Epic Games", hosts: &["store.epicgames.com", "epicgames.com"] },
    LinkKind { kind: "gog", group: "store", label: "GOG", hosts: &["gog.com"] },
    LinkKind { kind: "itch", group: "store", label: "itch.io", hosts: &["itch.io"] },
    LinkKind { kind: "apple", group: "store", label: "App Store", hosts: &["apps.apple.com", "itunes.apple.com"] },
    LinkKind { kind: "google-play", group: "store", label: "Google Play", hosts: &["play.google.com"] },
    LinkKind { kind: "discord", group: "community", label: "Discord", hosts: &["discord.gg", "discord.com", "discordapp.com"] },
    LinkKind { kind: "youtube", group: "community", label: "YouTube", hosts: &["youtube.com", "youtu.be"] },
    LinkKind { kind: "twitch", group: "community", label: "Twitch", hosts: &["twitch.tv"] },
    LinkKind { kind: "twitter", group: "community", label: "Twitter", hosts: &["twitter.com", "x.com"] },
    LinkKind { kind: "bluesky", group: "community", label: "Bluesky", hosts: &["bsky.app"] },
    LinkKind { kind: "instagram", group: "community", label: "Instagram", hosts: &["instagram.com"] },
    LinkKind { kind: "facebook", group: "community", label: "Facebook", hosts: &["facebook.com"] },
    LinkKind { kind: "reddit", group: "community", label: "Reddit", hosts: &["reddit.com"] },
    LinkKind { kind: "tiktok", group: "community", label: "TikTok", hosts: &["tiktok.com"] },
];

const SKIPPED: [&str; 4] = ["wikipedia.org", "fandom.com", "wikia.com", "igdb.com"];

static PRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)press|presskit|media-kit").unwrap());

pub struct Link {
    pub url: String,
    pub kind: String,
    pub group: String,
    pub label: String,
}

struct ParsedUrl {
    protocol: String,
    host: String,
    path: String,
    href: String,
}

/// new URL(raw) (WHATWG): protocol, hostname, pathname and href
fn parse_url(raw: &str) -> Option<ParsedUrl> {
    let u = url::Url::parse(raw).ok()?;
    Some(ParsedUrl { protocol: format!("{}:", u.scheme()), host: u.host_str().unwrap_or("").to_string(), path: u.path().to_string(), href: u.as_str().to_string() })
}

pub fn classify_links(urls: &[String]) -> Vec<Link> {
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for raw in urls {
        let Some(u) = parse_url(raw) else { continue };
        if u.protocol != "http:" && u.protocol != "https:" {
            continue;
        }
        let lower = u.host.strip_prefix("www.").unwrap_or(&u.host).to_lowercase();
        let host = lower.as_str();
        let matches = |candidate: &str| host == candidate || (host.len() > candidate.len() && host.ends_with(candidate) && host.as_bytes()[host.len() - candidate.len() - 1] == b'.');
        if SKIPPED.iter().any(|s| matches(s)) {
            continue;
        }
        let known = KINDS.iter().find(|k| k.hosts.iter().any(|h| matches(h)));
        let (kind, group, label, key) = match known {
            Some(k) => (k.kind, k.group, k.label, k.kind.to_string()),
            None if PRESS.is_match(&format!("{}{}", u.path, u.host)) => ("press", "other", "", u.href.clone()),
            None => ("website", "other", "", u.href.clone()),
        };
        if !seen.insert(key) {
            continue;
        }
        links.push(Link { url: u.href, kind: kind.into(), group: group.into(), label: label.into() });
    }
    links
}
