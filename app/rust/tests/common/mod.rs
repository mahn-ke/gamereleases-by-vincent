// Shared fixtures of the integration tests: test/helpers.js seededStore(), a fake HTTP upstream
// (IGDB, Twitch, OIDC) and a minimal SMTP sink
#![allow(dead_code)]

use gamereleases::config::{Config, IgdbConfig};
use gamereleases::db::{Db, NewGame, NewRelease, PooledStore, User};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub fn ms(iso: &str) -> i64 {
    gamereleases::clock::parse_iso(iso).unwrap()
}

pub fn release(day: &str, platform: &str) -> NewRelease {
    NewRelease { day: day.into(), platform: platform.into(), precision: "day".into() }
}

pub fn estimate(day: &str, platform: &str, precision: &str) -> NewRelease {
    NewRelease { day: day.into(), platform: platform.into(), precision: precision.into() }
}

pub fn game(id: i64, name: &str, hypes: i64, releases: Vec<NewRelease>) -> NewGame {
    NewGame { id, name: name.into(), hypes, releases, ..NewGame::default() }
}

pub struct Seeded {
    pub dir: tempfile::TempDir,
    pub db: Arc<Db>,
    pub alice: User,
    pub bob: User,
}

impl Seeded {
    pub fn store(&self) -> PooledStore {
        self.db.get()
    }
}

/// seededStore() of test/helpers.js
pub fn seeded() -> Seeded {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).unwrap();
    let store = db.get();
    let with = |mut g: NewGame, url: Option<&str>, cover: Option<&str>, art: Option<&str>, video: Option<&str>| {
        g.url = url.map(str::to_string);
        g.cover_image_id = cover.map(str::to_string);
        g.art_image_id = art.map(str::to_string);
        g.video_id = video.map(str::to_string);
        g
    };
    store.upsert_games(&[
        with(
            game(1, "Ova Magica", 30, vec![release("2026-11-14", "PlayStation 5"), release("2026-11-14", "Xbox Series X")]),
            Some("https://www.igdb.com/games/ova-magica"),
            Some("co1"),
            Some("sc1"),
            Some("vid1"),
        ),
        with(
            game(2, "Warhammer Survivors", 20, vec![release("2026-11-14", "Switch"), release("2026-12-01", "PC")]),
            Some("https://www.igdb.com/games/warhammer-survivors"),
            Some("co2"),
            None,
            None,
        ),
        game(3, "<script>alert(1)</script> Remastered", 0, vec![release("2026-11-15", "Switch")]),
        game(4, "Unannounced Sequel", 2, vec![]),
        with(
            game(5, "Starfall Saga", 50, vec![estimate("2026-11-30", "PC", "month"), estimate("2026-11-30", "PlayStation 5", "month")]),
            None,
            Some("co5"),
            Some("sc5"),
            None,
        ),
        game(6, "Harbor Lights", 1, vec![estimate("2026-12-31", "Switch", "quarter")]),
        game(7, "Someday Odyssey", 9, vec![estimate("2026-12-31", "PC", "year")]),
        game(8, "Year End Exact", 0, vec![release("2026-12-31", "PC")]),
    ]);
    let alice = store.upsert_user("sub-alice", "alice", Some("alice@example.test"), Some("Alice Example"), None);
    let bob = store.upsert_user("sub-bob", "bob", Some("bob@example.test"), Some("Bob Example"), None);
    drop(store);
    Seeded { dir, db, alice, bob }
}

pub type Handler = Arc<dyn Fn(String, String) -> Pin<Box<dyn Future<Output = (u16, String)> + Send>> + Send + Sync>;

/// A fake upstream: `handler(path_and_query, body)` -> (status, JSON text). Returns the base URL.
pub async fn serve(handler: Handler) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let handler = handler.clone();
        async move {
            let path = request.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default();
            let body = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
            let (status, text) = handler(path, String::from_utf8_lossy(&body).into_owned()).await;
            axum::http::Response::builder().status(status).header("content-type", "application/json").body(axum::body::Body::from(text)).unwrap()
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

/// A synchronous handler
pub fn handler(f: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static) -> Handler {
    let f = Arc::new(f);
    Arc::new(move |path, body| {
        let result = f(&path, &body);
        Box::pin(async move { result })
    })
}

pub fn igdb_config(base: &str) -> IgdbConfig {
    IgdbConfig { client_id: "cid".into(), client_secret: "secret".into(), api_url: format!("{base}/v4"), token_url: format!("{base}/token") }
}

pub fn token_reply() -> (u16, String) {
    (200, r#"{"access_token":"tok","expires_in":3600}"#.into())
}

/// One mail as received by the sink
#[derive(Clone, Debug)]
pub struct Received {
    pub to: String,
    pub data: String,
}

impl Received {
    /// A top-level header (unfolded)
    pub fn header(&self, name: &str) -> Option<String> {
        let head = self.data.split("\r\n\r\n").next().unwrap_or("");
        let mut lines: Vec<String> = Vec::new();
        for line in head.split("\r\n") {
            if line.starts_with([' ', '\t']) {
                if let Some(last) = lines.last_mut() {
                    last.push_str(line.trim_start());
                }
            } else {
                lines.push(line.to_string());
            }
        }
        lines.iter().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()))
    }

    /// The decoded body of the first part with this content type
    pub fn part(&self, content_type: &str) -> Option<String> {
        let index = self.data.find(&format!("Content-Type: {content_type}"))?;
        let rest = &self.data[index..];
        let (head, body) = rest.split_once("\r\n\r\n")?;
        let body = &body[..body.find("\r\n--").unwrap_or(body.len())];
        let encoding = head.lines().find_map(|l| l.strip_prefix("Content-Transfer-Encoding: ")).unwrap_or("7bit").trim().to_ascii_lowercase();
        Some(match encoding.as_str() {
            "base64" => {
                use base64::Engine;
                let compact: String = body.split_whitespace().collect();
                String::from_utf8(base64::engine::general_purpose::STANDARD.decode(compact).unwrap()).unwrap()
            }
            "quoted-printable" => decode_qp(body),
            _ => body.replace("\r\n", "\n"),
        })
    }
}

fn decode_qp(body: &str) -> String {
    let mut out = Vec::new();
    let bytes = body.replace("=\r\n", "").replace("\r\n", "\n").into_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'='
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

pub struct SmtpSink {
    pub port: u16,
    pub received: Arc<Mutex<Vec<Received>>>,
}

/// A plain SMTP server that accepts everything except RCPT TO addresses in `refuse`
pub async fn smtp_sink(refuse: Vec<String>) -> SmtpSink {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received: Arc<Mutex<Vec<Received>>> = Arc::default();
    let store = received.clone();
    tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else { return };
            let store = store.clone();
            let refuse = refuse.clone();
            tokio::spawn(async move {
                let (read, mut write) = socket.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 sink ESMTP\r\n").await.unwrap();
                let mut to = String::new();
                while let Ok(Some(line)) = lines.next_line().await {
                    let upper = line.to_ascii_uppercase();
                    let reply: &[u8] = if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                        b"250 sink\r\n"
                    } else if upper.starts_with("RCPT TO:") {
                        to = line[8..].trim().trim_matches(['<', '>']).to_string();
                        if refuse.contains(&to) { b"550 refused\r\n" } else { b"250 OK\r\n" }
                    } else if upper.starts_with("DATA") {
                        write.write_all(b"354 go\r\n").await.unwrap();
                        let mut data = String::new();
                        while let Ok(Some(l)) = lines.next_line().await {
                            if l == "." {
                                break;
                            }
                            data.push_str(l.strip_prefix('.').filter(|_| l.starts_with("..")).unwrap_or(&l));
                            data.push_str("\r\n");
                        }
                        store.lock().unwrap().push(Received { to: to.clone(), data });
                        b"250 queued\r\n"
                    } else if upper.starts_with("QUIT") {
                        let _ = write.write_all(b"221 bye\r\n").await;
                        return;
                    } else {
                        b"250 OK\r\n"
                    };
                    if write.write_all(reply).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    SmtpSink { port, received }
}

pub fn smtp_config(dir: &std::path::Path, port: u16) -> Config {
    let mut config = Config::for_tests(dir.to_path_buf());
    config.smtp.host = "127.0.0.1".into();
    config.smtp.port = port;
    config.smtp.security = "off".into();
    config
}

/// Waits until `check` holds (polling), failing after 15 s
pub async fn until(mut check: impl FnMut() -> bool) {
    for _ in 0..1500 {
        if check() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("condition not reached");
}
