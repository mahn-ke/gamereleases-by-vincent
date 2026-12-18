// Golden test: the behaviour of the former JS server, frozen. tests/golden/ was recorded from the JS
// app (app/main.js) by app/rust/parity/run.mjs --record, which only exists before the commit that
// deleted the JS server (`git log --diff-filter=D -1 -- app/main.js`; see the README). This test runs the Rust binary against the same fixture database and the
// same fake Twitch/IGDB, OIDC, SMTP and YouTube upstreams (ported from parity/fakes.mjs), replays every
// recorded step (requests, fake state changes, waits) and compares, after the same normalisation of
// random values, every response (status, relevant headers, body), the final database, the upstream
// requests and the mails with what the JS app produced.

use axum::extract::Request;
use axum::response::Response;
use base64::Engine;
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

const ORIGIN: &str = "https://gamereleases.example.test";

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn b64u(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

// Normalisation (compare.mjs) -------------------------------------------------------------------

fn is_token_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// Byte ranges of the random tokens of TOKEN (32 base64url characters standing alone, or after
/// %2F / %3D) or, with `len` 43, of STATE
fn token_spans(text: &str, len: usize) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !is_token_char(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_token_char(b[i]) {
            i += 1;
        }
        let run = i - start;
        if run == len {
            spans.push((start, i));
        } else if len == 32 && run == 34 && start > 0 && b[start - 1] == b'%' && (text[start..].starts_with("2F") || text[start..].starts_with("3D")) {
            spans.push((start + 2, i));
        }
    }
    spans
}

static PARAM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([?&](?:amp;)?(?:state|code_challenge)=|%3Fstate%3D|%26state%3D)[A-Za-z0-9_-]+").unwrap());
static UUID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}").unwrap());
static UPTIME_HTML: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<dt>Uptime</dt><dd>[^<]*</dd>").unwrap());
static UPTIME_JSON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""uptimeSeconds":\d+"#).unwrap());

fn alpha_only(t: &str) -> bool {
    t.bytes().all(|c| c.is_ascii_alphabetic())
}

/// tokenNormalizer(): random tokens become <tok1>, <tok2>, ... in order of appearance
struct Normalizer {
    known: HashSet<String>,
    seen: Vec<String>,
}

impl Normalizer {
    fn new(known: &HashSet<String>) -> Normalizer {
        Normalizer { known: known.clone(), seen: Vec::new() }
    }

    fn normalize(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (s, e) in token_spans(text, 32) {
            let token = &text[s..e];
            out.push_str(&text[last..s]);
            if self.known.contains(token) || alpha_only(token) || token.bytes().all(|c| c.is_ascii_digit()) {
                out.push_str(token);
            } else {
                let index = match self.seen.iter().position(|t| t == token) {
                    Some(i) => i,
                    None => {
                        self.seen.push(token.to_string());
                        self.seen.len() - 1
                    }
                };
                out.push_str(&format!("<tok{}>", index + 1));
            }
            last = e;
        }
        out.push_str(&text[last..]);
        let out = PARAM.replace_all(&out, "${1}<random>");
        let out = UUID.replace_all(&out, "<uuid>");
        let out = UPTIME_HTML.replace_all(&out, "<dt>Uptime</dt><dd><uptime></dd>");
        UPTIME_JSON.replace_all(&out, "\"uptimeSeconds\":<uptime>").into_owned()
    }

    /// The reverse: placeholders of a recorded request back to this run's values
    fn denormalize(&self, text: &str) -> String {
        static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<tok(\d+)>").unwrap());
        PLACEHOLDER
            .replace_all(text, |c: &regex::Captures| {
                let n: usize = c[1].parse().unwrap();
                self.seen.get(n - 1).cloned().unwrap_or_else(|| panic!("placeholder <tok{n}> before its value was seen"))
            })
            .into_owned()
    }
}

// HTTP --------------------------------------------------------------------------------------------

struct Http {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Http {
    /// Headers.get(): repeated values joined with ", "
    fn get(&self, name: &str) -> Option<String> {
        let values: Vec<&str> = self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect();
        if values.is_empty() { None } else { Some(values.join(", ")) }
    }
}

/// One request on its own connection, exactly the given headers (like node:http in run.mjs)
async fn raw_request(port: u16, method: &str, path: &str, headers: &[(String, String)], body: Option<&str>) -> Http {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        head.push_str(&format!("content-length: {}\r\n", b.len()));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.unwrap();
    if let Some(b) = body {
        stream.write_all(b.as_bytes()).await.unwrap();
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("response head");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    Http { status, headers, body: raw[split + 4..].to_vec() }
}

const HEADERS: [&str; 11] = ["content-type", "cache-control", "location", "content-security-policy", "x-content-type-options", "referrer-policy", "vary", "etag", "content-length", "allow", "content-disposition"];

fn is_text(content_type: Option<&str>) -> bool {
    let t = content_type.unwrap_or("");
    t.starts_with("text/") || t.starts_with("application/json") || t.starts_with("application/javascript") || t.contains("svg")
}

/// record() of compare.mjs
fn record(name: &str, response: &Http, normalize: &mut Normalizer, compare_body: bool, is_static: bool) -> Value {
    let mut headers = Map::new();
    for key in HEADERS {
        if let Some(v) = response.get(key) {
            headers.insert(key.into(), json!(v));
        }
    }
    if is_static {
        headers.remove("etag");
    }
    let cookies: Vec<&str> = response.headers.iter().filter(|(k, _)| k == "set-cookie").map(|(_, v)| v.as_str()).collect();
    if !cookies.is_empty() {
        headers.insert("set-cookie".into(), json!(cookies.join("\n")));
    }
    let content_type = headers.get("content-type").and_then(Value::as_str).map(str::to_string);
    let before = if is_text(content_type.as_deref()) {
        String::from_utf8_lossy(&response.body).into_owned()
    } else if response.body.is_empty() {
        String::new()
    } else {
        format!("<{} bytes sha256 {}>", response.body.len(), sha256_hex(&response.body))
    };
    let mut body = normalize.normalize(&before);
    for key in ["location", "set-cookie"] {
        if let Some(v) = headers.get(key).and_then(Value::as_str).map(str::to_string) {
            headers.insert(key.into(), json!(normalize.normalize(&v)));
        }
    }
    if headers.contains_key("etag") && body != before {
        headers.insert("etag".into(), json!("<etag of normalized body>"));
    }
    if !compare_body {
        body = "<not compared>".into();
    }
    json!({ "name": name, "status": response.status, "headers": headers, "body": body })
}

// Database dump -----------------------------------------------------------------------------------

fn dump_database(file: &Path, known: &HashSet<String>) -> Value {
    let db = rusqlite::Connection::open_with_flags(file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let norm = |s: &str| -> String {
        let mut out = String::new();
        let mut last = 0;
        for (a, b) in token_spans(s, 32) {
            let t = &s[a..b];
            out.push_str(&s[last..a]);
            out.push_str(if known.contains(t) || alpha_only(t) { t } else { "<random>" });
            last = b;
        }
        out.push_str(&s[last..]);
        let mut out2 = String::new();
        let mut last = 0;
        for (a, b) in token_spans(&out, 43) {
            out2.push_str(&out[last..a]);
            out2.push_str("<state>");
            last = b;
        }
        out2.push_str(&out[last..]);
        UUID.replace_all(&out2, "<uuid>").into_owned()
    };
    let mut dump = Map::new();
    let tables: Vec<String> = {
        let mut st = db.prepare("select name from sqlite_master where type = 'table' order by name").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    for table in tables {
        let columns: Vec<Value> = {
            let mut st = db.prepare(&format!("pragma table_info({table})")).unwrap();
            st.query_map([], |r| {
                let dflt: Option<String> = r.get(4)?;
                Ok(json!(format!("{} {} {} {} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?, dflt.as_deref().unwrap_or("null"), r.get::<_, i64>(5)?)))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        let mut rows: Vec<String> = {
            let mut st = db.prepare(&format!("select * from {table}")).unwrap();
            let n = st.column_count();
            st.query_map([], |r| {
                let values: Vec<Value> = (0..n)
                    .map(|i| match r.get_ref(i).unwrap() {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(v) => json!(v),
                        // JS numbers: integral reals print without a fraction
                        rusqlite::types::ValueRef::Real(v) if v.fract() == 0.0 && v.abs() < 1e15 => json!(v as i64),
                        rusqlite::types::ValueRef::Real(v) => json!(v),
                        rusqlite::types::ValueRef::Text(t) => json!(norm(&String::from_utf8_lossy(t))),
                        rusqlite::types::ValueRef::Blob(b) => json!(format!("<blob {}>", b.len())),
                    })
                    .collect();
                Ok(Value::Array(values).to_string())
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        rows.sort();
        dump.insert(table, json!({ "columns": columns, "rows": rows }));
    }
    let indexes: Vec<Value> = {
        let mut st = db.prepare("select name, tbl_name from sqlite_master where type = 'index' order by name").unwrap();
        st.query_map([], |r| Ok(json!(format!("{} on {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?)))).unwrap().map(Result::unwrap).collect()
    };
    dump.insert("indexes".into(), Value::Array(indexes));
    Value::Object(dump)
}

// Mails --------------------------------------------------------------------------------------------

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn from_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| c as u32 as u8).collect()
}

fn decode_words(value: &str) -> String {
    static JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\?=\s+=\?").unwrap());
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)=\?([^?]+)\?([bq])\?([^?]*)\?=").unwrap());
    static HEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)=([0-9a-f]{2})").unwrap());
    let joined = JOIN.replace_all(value, "?==?");
    WORD.replace_all(&joined, |c: &regex::Captures| {
        let bytes = if c[2].eq_ignore_ascii_case("b") {
            base64::engine::general_purpose::STANDARD.decode(&c[3]).unwrap_or_default()
        } else {
            let t = c[3].replace('_', " ");
            from_latin1(&HEX.replace_all(&t, |h: &regex::Captures| ((u8::from_str_radix(&h[1], 16).unwrap()) as char).to_string()))
        };
        if c[1].to_ascii_lowercase().replace('-', "") == "utf8" { String::from_utf8_lossy(&bytes).into_owned() } else { latin1(&bytes) }
    })
    .into_owned()
}

fn parse_headers(text: &str) -> HashMap<String, String> {
    static FOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r\n[ \t]+").unwrap());
    let unfolded = FOLD.replace_all(text, " ");
    let mut headers = HashMap::new();
    for line in unfolded.split("\r\n") {
        if let Some(i) = line.find(':')
            && i > 0
        {
            headers.insert(line[..i].trim().to_ascii_lowercase(), line[i + 1..].trim().to_string());
        }
    }
    headers
}

fn param(header: Option<&String>, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"(?i){name}\*?=(?:"([^"]*)"|([^;\s]+))"#)).unwrap();
    let c = re.captures(header?)?;
    c.get(1).or(c.get(2)).map(|m| m.as_str().to_string())
}

fn parse_part(raw: &str, leaves: &mut Vec<Value>) -> HashMap<String, String> {
    static QP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)=([0-9A-F]{2})").unwrap());
    let split = raw.find("\r\n\r\n");
    let headers = parse_headers(match split {
        Some(i) => &raw[..i],
        None => raw,
    });
    let body = split.map(|i| &raw[i + 4..]).unwrap_or("");
    let content_type = headers.get("content-type").cloned().unwrap_or_else(|| "text/plain".into());
    let kind = content_type.split(';').next().unwrap().trim().to_ascii_lowercase();
    if kind.starts_with("multipart/") {
        let boundary = param(headers.get("content-type"), "boundary").unwrap();
        for part in body.split(&format!("--{boundary}")).skip(1) {
            if part.starts_with("--") {
                break;
            }
            let part = part.strip_prefix("\r\n").unwrap_or(part);
            let part = part.strip_suffix("\r\n").unwrap_or(part);
            parse_part(part, leaves);
        }
        return headers;
    }
    let encoding = headers.get("content-transfer-encoding").cloned().unwrap_or_else(|| "7bit".into()).to_ascii_lowercase();
    let bytes = match encoding.as_str() {
        "base64" => base64::engine::general_purpose::STANDARD.decode(body.split_whitespace().collect::<String>()).unwrap_or_default(),
        "quoted-printable" => from_latin1(&QP.replace_all(&body.replace("=\r\n", ""), |h: &regex::Captures| ((u8::from_str_radix(&h[1], 16).unwrap()) as char).to_string())),
        _ => from_latin1(body),
    };
    let disposition = headers.get("content-disposition").map(|d| d.split(';').next().unwrap().trim().to_string()).filter(|d| !d.is_empty());
    let mut leaf = json!({
        "type": kind,
        "cid": headers.get("content-id").map(|c| c.replace(['<', '>'], "")),
        "disposition": disposition,
        "filename": param(headers.get("content-disposition"), "filename").or_else(|| param(headers.get("content-type"), "name")),
    });
    if kind.starts_with("text/") {
        let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        leaf["text"] = json!(text.trim_end_matches('\n'));
    } else {
        leaf["sha256"] = json!(sha256_hex(&bytes));
    }
    leaves.push(leaf);
    headers
}

fn addresses(value: Option<&String>) -> Vec<Value> {
    static ADDR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[^\s<>",]+@[^\s<>",]+"#).unwrap());
    ADDR.find_iter(value.map(String::as_str).unwrap_or("")).map(|m| json!(m.as_str())).collect()
}

fn parse_mail(mail: &SinkMail, normalize: &mut Normalizer) -> Value {
    let mut leaves = Vec::new();
    let headers = parse_part(&latin1(&mail.raw), &mut leaves);
    for leaf in &mut leaves {
        if let Some(text) = leaf.get("text").and_then(Value::as_str).map(str::to_string) {
            leaf["text"] = json!(normalize.normalize(&text));
        }
    }
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<[^>]*>|""#).unwrap());
    json!({
        "envelope": { "from": mail.from, "to": mail.to },
        "subject": decode_words(headers.get("subject").map(String::as_str).unwrap_or("")),
        "fromName": NAME.replace_all(&decode_words(headers.get("from").map(String::as_str).unwrap_or("")), "").trim(),
        "fromAddresses": addresses(headers.get("from")),
        "to": addresses(headers.get("to")),
        "listUnsubscribe": headers.get("list-unsubscribe"),
        "listUnsubscribePost": headers.get("list-unsubscribe-post"),
        "parts": leaves,
    })
}

/// summarizeLog(): IGDB/discovery as a set, popularity as the union of ids, the rest in order
fn summarize_log(log: &[Value]) -> Value {
    static IDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where game_id = \(([\d,]+)\)").unwrap());
    let mut background = BTreeSet::new();
    let mut popularity = BTreeSet::new();
    let mut ordered = Vec::new();
    for entry in log {
        let path = entry["path"].as_str().unwrap();
        if path == "/v4/popularity_primitives" {
            if let Some(c) = IDS.captures(entry["body"].as_str().unwrap_or("")) {
                popularity.extend(c[1].split(',').map(|id| id.parse::<i64>().unwrap()));
            }
        } else if path.starts_with("/v4/") || path == "/oauth2/token" || path.ends_with("openid-configuration") {
            background.insert(entry.to_string());
        } else {
            ordered.push(entry.clone());
        }
    }
    json!({ "background": background.into_iter().collect::<Vec<_>>(), "popularityIds": popularity.into_iter().collect::<Vec<_>>(), "interactive": ordered })
}

// Fakes (fakes.mjs) -----------------------------------------------------------------------------

struct SinkMail {
    from: Option<String>,
    to: Vec<String>,
    raw: Vec<u8>,
}

#[derive(Default)]
struct FakeState {
    log: Vec<Value>,
    mails: Vec<SinkMail>,
    codes: HashMap<String, (String, String, String)>,
    code_count: usize,
    held: Vec<oneshot::Sender<()>>,
    hold: bool,
    next_user: String,
    silent_error: Option<String>,
    deny: bool,
}

struct Fakes {
    catalog: Value,
    base: String,
    state: Mutex<FakeState>,
}

impl Fakes {
    fn issuer(&self) -> String {
        format!("{}/realms/test", self.base)
    }

    fn client(&self, key: &str) -> String {
        self.catalog["client"][key].as_str().unwrap().to_string()
    }
}

fn page(items: Vec<Value>, body: &str) -> Vec<Value> {
    static LIMIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"limit (\d+);").unwrap());
    static OFFSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"offset (\d+);").unwrap());
    let limit: usize = LIMIT.captures(body).map(|c| c[1].parse().unwrap()).unwrap_or(10);
    let offset: usize = OFFSET.captures(body).map(|c| c[1].parse().unwrap()).unwrap_or(0);
    items.into_iter().skip(offset).take(limit).collect()
}

fn id_list(body: &str) -> Option<Vec<i64>> {
    static MANY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where id = \(([\d,]+)\)").unwrap());
    static ONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where id = (\d+);").unwrap());
    if let Some(c) = MANY.captures(body) {
        return Some(c[1].split(',').map(|x| x.parse().unwrap()).collect());
    }
    ONE.captures(body).map(|c| vec![c[1].parse().unwrap()])
}

/// IGDB answers: Ok(json) or Err(status)
fn igdb(catalog: &Value, endpoint: &str, body: &str) -> Result<Value, u16> {
    static WINDOW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where release_dates\.date >= (\d+) & release_dates\.date < (\d+);").unwrap());
    static SEARCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"search "([^"]*)";"#).unwrap());
    static SINCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where start_time >= (-?\d+) \| start_time = null;").unwrap());
    static GAME_IDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"where game_id = \(([\d,]+)\)").unwrap());
    let games = catalog["games"].as_array().unwrap();
    let game = |id: i64| games.iter().find(|g| g["id"].as_i64() == Some(id));
    match endpoint {
        "games/count" | "games" => {
            if let Some(c) = WINDOW.captures(body) {
                let (from, to): (f64, f64) = (c[1].parse().unwrap(), c[2].parse().unwrap());
                let hits: Vec<Value> = games
                    .iter()
                    .filter(|g| g["release_dates"].as_array().unwrap().iter().any(|r| r["date"].as_f64().is_some_and(|d| d >= from && d < to)))
                    .cloned()
                    .collect();
                return Ok(if endpoint == "games/count" { json!({ "count": hits.len() }) } else { Value::Array(page(hits, body)) });
            }
            if let Some(c) = SEARCH.captures(body) {
                if c[1].contains("broken") {
                    return Err(500);
                }
                let q = c[1].to_lowercase();
                return Ok(Value::Array(games.iter().filter(|g| g["name"].as_str().unwrap().to_lowercase().contains(&q)).take(40).cloned().collect()));
            }
            let ids = id_list(body).unwrap_or_default();
            if body.starts_with("fields summary") {
                let details = &catalog["details"][ids[0].to_string()];
                if details == "fail" {
                    return Err(500);
                }
                return Ok(if details == "none" || game(ids[0]).is_none() { json!([]) } else { json!([details]) });
            }
            Ok(Value::Array(ids.iter().filter_map(|id| game(*id).cloned()).collect()))
        }
        "events" => {
            let events = catalog["events"].as_array().unwrap();
            if let Some(ids) = id_list(body) {
                return Ok(Value::Array(events.iter().filter(|e| ids.contains(&e["id"].as_i64().unwrap())).cloned().collect()));
            }
            let since: f64 = SINCE.captures(body).map(|c| c[1].parse().unwrap()).unwrap_or(0.0);
            let mut list: Vec<Value> = events.iter().filter(|e| e["start_time"].is_null() || e["start_time"].as_f64().unwrap() >= since).cloned().collect();
            list.sort_by_key(|e| e["id"].as_i64().unwrap());
            Ok(Value::Array(page(list, body)))
        }
        "game_videos" => {
            let videos = catalog["videos"].as_array().unwrap();
            Ok(Value::Array(id_list(body).unwrap_or_default().iter().filter_map(|id| videos.iter().find(|v| v["id"].as_i64() == Some(*id)).cloned()).collect()))
        }
        "popularity_primitives" => {
            let ids: Vec<i64> = GAME_IDS.captures(body).unwrap()[1].split(',').map(|x| x.parse().unwrap()).collect();
            let mut rows = Vec::new();
            for id in ids {
                if let Some(score) = catalog["popularity"][id.to_string()].as_array() {
                    for (i, value) in score.iter().enumerate() {
                        rows.push(json!({ "id": id * 10 + i as i64, "game_id": id, "popularity_type": i + 1, "value": value }));
                    }
                }
            }
            rows.sort_by_key(|r| r["id"].as_i64().unwrap());
            Ok(Value::Array(page(rows, body)))
        }
        _ => Err(404),
    }
}

fn reply(status: u16, content_type: Option<&str>, body: Vec<u8>) -> Response {
    let mut b = Response::builder().status(status);
    if let Some(t) = content_type {
        b = b.header("content-type", t);
    }
    b.body(axum::body::Body::from(body)).unwrap()
}

fn json_reply(status: u16, value: &Value) -> Response {
    reply(status, Some("application/json"), value.to_string().into_bytes())
}

fn jwt(claims: &Value) -> String {
    format!("{}.{}.signature", b64u(json!({ "alg": "RS256", "typ": "JWT", "kid": "k1" }).to_string().as_bytes()), b64u(claims.to_string().as_bytes()))
}

async fn fake_handle(fakes: Arc<Fakes>, request: Request) -> Response {
    let method = request.method().to_string();
    let uri = request.uri().clone();
    let headers = request.headers().clone();
    let body = if method == "POST" {
        String::from_utf8_lossy(&axum::body::to_bytes(request.into_body(), usize::MAX).await.unwrap()).into_owned()
    } else {
        String::new()
    };
    let path = uri.path().to_string();
    let search = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    let query: Vec<(String, String)> = url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()).into_owned().collect();
    let q = |k: &str| query.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let mut entry = Map::new();
    entry.insert("method".into(), json!(method));
    entry.insert("path".into(), json!(path));
    entry.insert("query".into(), json!(search));
    entry.insert("body".into(), json!(body));
    let issuer = fakes.issuer();
    let log = |entry: Map<String, Value>| fakes.state.lock().unwrap().log.push(Value::Object(entry));

    if path == "/oauth2/token" {
        static SECRET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"client_secret=[^&]*").unwrap());
        entry.insert("query".into(), json!(SECRET.replace(&search, "client_secret=<set>")));
        log(entry);
        if q("client_id") != Some(fakes.client("twitchId")) || q("client_secret") != Some(fakes.client("twitchSecret")) {
            return json_reply(400, &json!({}));
        }
        return json_reply(200, &json!({ "access_token": "twitch-token", "expires_in": 5000000, "token_type": "bearer" }));
    }
    if let Some(endpoint) = path.strip_prefix("/v4/") {
        let header = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
        let auth = header("client-id") == Some(fakes.client("twitchId")) && header("authorization").as_deref() == Some("Bearer twitch-token");
        entry.insert("auth".into(), json!(auth));
        if !auth {
            log(entry);
            return json_reply(401, &json!({ "message": "unauthorized" }));
        }
        let held = {
            let mut state = fakes.state.lock().unwrap();
            state.log.push(Value::Object(entry));
            if endpoint == "popularity_primitives" && state.hold {
                let (tx, rx) = oneshot::channel();
                state.held.push(tx);
                Some(rx)
            } else {
                None
            }
        };
        if let Some(rx) = held {
            let _ = rx.await;
            return reply(500, None, b"released".to_vec());
        }
        return match igdb(&fakes.catalog, endpoint, &body) {
            Ok(value) => json_reply(200, &value),
            Err(status) => reply(status, Some("text/plain"), b"upstream failure".to_vec()),
        };
    }
    if path.starts_with("/vi/") {
        log(entry);
        let id = path.split('/').nth(2).unwrap_or("");
        if id.starts_with("missing") {
            return reply(404, None, Vec::new());
        }
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0];
        bytes.extend(format!("JFIF-{id}").bytes());
        return reply(200, Some("image/jpeg"), bytes);
    }
    if path == "/realms/test/.well-known/openid-configuration" {
        log(entry);
        return json_reply(
            200,
            &json!({
                "issuer": issuer, "authorization_endpoint": format!("{issuer}/protocol/openid-connect/auth"), "token_endpoint": format!("{issuer}/protocol/openid-connect/token"),
                "jwks_uri": format!("{issuer}/protocol/openid-connect/certs"), "response_types_supported": ["code"], "subject_types_supported": ["public"],
                "id_token_signing_alg_values_supported": ["RS256"], "code_challenge_methods_supported": ["S256"], "authorization_response_iss_parameter_supported": true,
                "token_endpoint_auth_methods_supported": ["client_secret_post", "client_secret_basic"],
            }),
        );
    }
    if path == "/realms/test/protocol/openid-connect/auth" {
        entry.insert("query".into(), json!(query.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(",")));
        entry.insert(
            "params".into(),
            json!({ "client_id": q("client_id"), "redirect_uri": q("redirect_uri"), "response_type": q("response_type"), "scope": q("scope"),
                "code_challenge_method": q("code_challenge_method"), "prompt": q("prompt") }),
        );
        let mut state = fakes.state.lock().unwrap();
        state.log.push(Value::Object(entry));
        let mut back = url::Url::parse(&q("redirect_uri").unwrap()).unwrap();
        let mut pairs: Vec<(String, String)> = back.query_pairs().into_owned().collect();
        pairs.push(("state".into(), q("state").unwrap_or_default()));
        if state.deny {
            pairs.push(("error".into(), "access_denied".into()));
            pairs.push(("error_description".into(), "Nope".into()));
        } else if q("prompt").as_deref() == Some("none") && state.silent_error.is_some() {
            pairs.push(("error".into(), state.silent_error.clone().unwrap()));
        } else {
            state.code_count += 1;
            let code = format!("code-{}", state.code_count);
            let grant = (state.next_user.clone(), q("code_challenge").unwrap_or_default(), q("redirect_uri").unwrap_or_default());
            state.codes.insert(code.clone(), grant);
            pairs.push(("code".into(), code));
        }
        pairs.push(("iss".into(), issuer));
        let serialized = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
        back.set_query(Some(&serialized));
        return Response::builder().status(302).header("location", back.as_str()).body(axum::body::Body::empty()).unwrap();
    }
    if path == "/realms/test/protocol/openid-connect/token" {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
        let f = |k: &str| form.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        let mut keys: Vec<&str> = form.iter().map(|(k, _)| k.as_str()).collect();
        keys.sort();
        entry.insert("body".into(), json!(keys.join(",")));
        let (mut id, mut secret) = (f("client_id"), f("client_secret"));
        if let Some(basic) = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Basic ")) {
            let decoded = String::from_utf8_lossy(&base64::engine::general_purpose::STANDARD.decode(basic).unwrap_or_default()).into_owned();
            let (a, b) = decoded.split_once(':').unwrap_or((&decoded, ""));
            let dec = |s: &str| url::form_urlencoded::parse(format!("x={}", s.replace('+', "%2B")).as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or_default();
            id = Some(dec(a));
            secret = Some(dec(b));
        }
        let mut state = fakes.state.lock().unwrap();
        let code = f("code").unwrap_or_default();
        let grant = state.codes.remove(&code);
        let verifier = f("code_verifier").unwrap_or_default();
        let ok = id == Some(fakes.client("oidcId"))
            && secret == Some(fakes.client("oidcSecret"))
            && f("grant_type").as_deref() == Some("authorization_code")
            && grant.as_ref().is_some_and(|(_, challenge, redirect)| Some(redirect.clone()) == f("redirect_uri") && b64u(&Sha256::digest(verifier.as_bytes())) == *challenge);
        entry.insert("ok".into(), json!(ok));
        state.log.push(Value::Object(entry));
        if !ok {
            return json_reply(400, &json!({ "error": "invalid_grant", "error_description": "Code not valid" }));
        }
        let user = fakes.catalog["oidcUsers"][grant.unwrap().0.as_str()].as_object().unwrap().clone();
        let admin = user.get("admin") == Some(&Value::Bool(true));
        let now = fakes.catalog["now"].as_i64().unwrap();
        let mut id_claims = Map::new();
        for (k, v) in [("iss", json!(issuer)), ("aud", json!(fakes.client("oidcId"))), ("azp", json!(fakes.client("oidcId"))), ("iat", json!(now)), ("exp", json!(now + 300)), ("auth_time", json!(now))] {
            id_claims.insert(k.into(), v);
        }
        for (k, v) in &user {
            if k != "admin" {
                id_claims.insert(k.clone(), v.clone());
            }
        }
        let resource_access = if admin { json!({ "realm-management": { "roles": ["view-users", "manage-realm"] } }) } else { json!({ "account": { "roles": ["view-profile"] } }) };
        let access = json!({ "iss": issuer, "sub": user["sub"], "aud": "account", "azp": fakes.client("oidcId"), "iat": now, "exp": now + 280, "typ": "Bearer", "resource_access": resource_access });
        return json_reply(
            200,
            &json!({ "access_token": jwt(&access), "id_token": jwt(&Value::Object(id_claims)), "token_type": "Bearer", "expires_in": 280, "scope": "openid profile email" }),
        );
    }
    log(entry);
    reply(404, None, Vec::new())
}

async fn smtp_session(fakes: Arc<Fakes>, mut socket: tokio::net::TcpStream) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut data: Option<Vec<u8>> = None;
    let (mut from, mut to) = (None, Vec::new());
    let _ = socket.write_all(b"220 sink ESMTP\r\n").await;
    let mut chunk = [0u8; 8192];
    loop {
        let n = match socket.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        buffer.extend_from_slice(&chunk[..n]);
        loop {
            if let Some(d) = data.as_mut() {
                let Some(end) = buffer.windows(5).position(|w| w == b"\r\n.\r\n") else { break };
                d.extend_from_slice(&buffer[..end + 2]);
                buffer.drain(..end + 5);
                let text = latin1(d);
                static STUFFED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\.\.").unwrap());
                let raw = from_latin1(&STUFFED.replace_all(&text, "."));
                fakes.state.lock().unwrap().mails.push(SinkMail { from: from.take(), to: std::mem::take(&mut to), raw });
                data = None;
                let _ = socket.write_all(b"250 queued\r\n").await;
                continue;
            }
            let Some(line) = buffer.windows(2).position(|w| w == b"\r\n") else { break };
            let command = latin1(&buffer[..line]);
            buffer.drain(..line + 2);
            let verb = command.chars().take(4).collect::<String>().to_uppercase();
            static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([^>]*)>").unwrap());
            let address = || ADDRESS.captures(&command).map(|c| c[1].to_string());
            let answer: &[u8] = match verb.as_str() {
                "EHLO" => b"250-sink\r\n250-8BITMIME\r\n250 SMTPUTF8\r\n",
                "HELO" => b"250 sink\r\n",
                "MAIL" => {
                    from = address();
                    b"250 ok\r\n"
                }
                "RCPT" => {
                    to.extend(address());
                    b"250 ok\r\n"
                }
                "DATA" => {
                    data = Some(Vec::new());
                    b"354 go ahead\r\n"
                }
                "QUIT" => {
                    let _ = socket.write_all(b"221 bye\r\n").await;
                    return;
                }
                _ => b"250 ok\r\n",
            };
            let _ = socket.write_all(answer).await;
        }
    }
}

/// The port the goldens were recorded with: it is part of recorded URLs and of the ID tokens in the
/// database (below the ephemeral port ranges, so other tests' random ports cannot take it)
const FAKES_PORT: u16 = 18617;

async fn start_fakes(catalog: Value) -> (Arc<Fakes>, u16) {
    let http = tokio::net::TcpListener::bind(("127.0.0.1", FAKES_PORT)).await.expect("port 18617 for the fake upstreams");
    let base = format!("http://127.0.0.1:{}", http.local_addr().unwrap().port());
    let fakes = Arc::new(Fakes { catalog, base, state: Mutex::new(FakeState { next_user: "alice".into(), ..FakeState::default() }) });
    let app = {
        let fakes = fakes.clone();
        axum::Router::new().fallback(move |request: Request| fake_handle(fakes.clone(), request))
    };
    tokio::spawn(async move { axum::serve(http, app).await.unwrap() });
    let smtp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let smtp_port = smtp.local_addr().unwrap().port();
    {
        let fakes = fakes.clone();
        tokio::spawn(async move {
            loop {
                let (socket, _) = smtp.accept().await.unwrap();
                tokio::spawn(smtp_session(fakes.clone(), socket));
            }
        });
    }
    (fakes, smtp_port)
}

// The run ------------------------------------------------------------------------------------------

struct Server {
    child: std::process::Child,
    port: u16,
    data_dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn get_json(port: u16, path: &str, cookie: &str) -> Value {
    let r = raw_request(port, "GET", path, &[("cookie".into(), cookie.into())], None).await;
    serde_json::from_slice(&r.body).unwrap_or(Value::Null)
}

/// Waits for the background work of the startup (sync, events, popularity, mails) to finish
async fn settle(server: &Server, fakes: &Fakes) {
    let admin = "gr_session=sess-admin";
    let mut streak = 0;
    for i in 0.. {
        assert!(i < 600, "background work did not settle");
        let status = get_json(server.port, "/api/admin/status", admin).await;
        let pop = get_json(server.port, "/api/popscore", admin).await;
        let notified = rusqlite::Connection::open_with_flags(server.data_dir.join("gamereleases.sqlite"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()
            .and_then(|db| db.query_row("select value from meta where key = 'last_notify_day'", [], |r| r.get::<_, String>(0)).ok());
        let idle = status["sync"]["running"] == false
            && !status["sync"]["lastResult"].is_null()
            && status["events"]["running"] == false
            && !status["events"]["lastSync"].is_null()
            && pop["running"] == false
            && notified.as_deref() == Some("2026-11-10");
        streak = if idle { streak + 1 } else { 0 };
        if streak >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let mut last = usize::MAX;
    loop {
        let count = fakes.state.lock().unwrap().mails.len();
        if count == last {
            break;
        }
        last = count;
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
}

fn first_difference(a: &str, b: &str) -> String {
    let i = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let cut = |s: &str| {
        let from = s.floor_char_boundary(i.saturating_sub(120));
        let to = s.floor_char_boundary((i + 200).min(s.len()));
        format!("{:?}", &s[from..to])
    };
    format!("at byte {i}\n    expected {}\n    actual   {}", cut(a), cut(b))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rust_server_reproduces_the_recorded_js_behaviour() {
    let dir = golden_dir();
    let catalog: Value = serde_json::from_slice(&std::fs::read(dir.join("catalog.json")).unwrap()).unwrap();
    let steps: Vec<Value> = serde_json::from_slice(&std::fs::read(dir.join("steps.json")).unwrap()).unwrap();
    let mut expected_text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(dir.join("expected.json.gz")).unwrap()).read_to_string(&mut expected_text).unwrap();
    let expected: Value = serde_json::from_str(&expected_text).unwrap();
    let known: HashSet<String> = catalog["known"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();

    let (fakes, smtp_port) = start_fakes(catalog.clone()).await;
    let work = tempfile::tempdir().unwrap();
    let data_dir = work.path().join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::copy(dir.join("fixture.sqlite"), data_dir.join("gamereleases.sqlite")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let client = |k: &str| catalog["client"][k].as_str().unwrap().to_string();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_gamereleases"))
        .env_clear()
        .envs([
            ("PORT", port.to_string()),
            ("APP_BASE_URL", ORIGIN.into()),
            ("DATA_DIR", data_dir.display().to_string()),
            ("OAUTH_URL", fakes.issuer()),
            ("OAUTH_NAME", "TestSSO".into()),
            ("OAUTH_CLIENT_ID", client("oidcId")),
            ("OAUTH_CLIENT_SECRET", client("oidcSecret")),
            ("TWITCH_CLIENT_ID", client("twitchId")),
            ("TWITCH_CLIENT_SECRET", client("twitchSecret")),
            ("SMTP_HOST", "127.0.0.1".into()),
            ("SMTP_PORT", smtp_port.to_string()),
            ("SMTP_SECURITY", "off".into()),
            ("SMTP_FROM", "Game Releases <releases@example.test>".into()),
            ("DEFAULT_FOLLOWS", "user002:bob, newbie-user:alice".into()),
            ("DEFAULT_USER_LOCALE", "de".into()),
            ("GAMERELEASES_TEST_NOW_MS", catalog["nowMs"].as_i64().unwrap().to_string()),
            ("GAMERELEASES_TEST_IGDB_URL", format!("{}/v4", fakes.base)),
            ("GAMERELEASES_TEST_TWITCH_TOKEN_URL", format!("{}/oauth2/token", fakes.base)),
            ("GAMERELEASES_TEST_YOUTUBE_URL", fakes.base.clone()),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let server = Server { child, port, data_dir: data_dir.clone() };
    for i in 0.. {
        assert!(i < 200, "server did not start");
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    settle(&server, &fakes).await;

    let mut normalize = Normalizer::new(&known);
    let mut records: Vec<Value> = Vec::new();
    let mut last: Option<Http> = None;
    let mut callback: Option<String> = None;
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    for step in &steps {
        match step["kind"].as_str().unwrap() {
            "fake" => {
                let mut state = fakes.state.lock().unwrap();
                let value = &step["value"];
                match step["key"].as_str().unwrap() {
                    "nextUser" => state.next_user = value.as_str().unwrap().to_string(),
                    "silentError" => state.silent_error = value.as_str().map(str::to_string),
                    "deny" => state.deny = value.as_bool().unwrap(),
                    "hold" => state.hold = value.as_bool().unwrap(),
                    other => panic!("unknown fake state {other}"),
                }
            }
            "release" => {
                for tx in fakes.state.lock().unwrap().held.drain(..) {
                    let _ = tx.send(());
                }
            }
            "settle" => settle(&server, &fakes).await,
            "sleep" => tokio::time::sleep(Duration::from_millis(step["ms"].as_u64().unwrap())).await,
            "popscore-idle" => {
                for _ in 0..100 {
                    if get_json(port, "/api/popscore", "gr_session=sess-admin").await["running"] != true {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
            "authorize" => {
                let location = last.as_ref().and_then(|r| r.get("location")).expect("a redirect to the provider");
                let response = http.get(&location).send().await.unwrap();
                let back = url::Url::parse(response.headers()["location"].to_str().unwrap()).unwrap();
                callback = Some(format!("{}?{}", back.path(), back.query().unwrap_or("")));
            }
            "req" => {
                let recorded_path = step["path"].as_str().unwrap();
                let path = if recorded_path == "<callback>" {
                    callback.take().expect("authorize before the callback")
                } else {
                    let actual = normalize.denormalize(recorded_path);
                    normalize.normalize(&actual);
                    actual
                };
                let headers: Vec<(String, String)> = step["headers"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| {
                        let actual = normalize.denormalize(v.as_str().unwrap());
                        normalize.normalize(&actual);
                        (k.clone(), actual)
                    })
                    .collect();
                let body = step["body"].as_str().map(|b| {
                    let actual = normalize.denormalize(b);
                    normalize.normalize(&actual);
                    actual
                });
                let response = raw_request(port, step["method"].as_str().unwrap(), &path, &headers, body.as_deref()).await;
                records.push(record(
                    step["name"].as_str().unwrap(),
                    &response,
                    &mut normalize,
                    step["compareBody"].as_bool().unwrap(),
                    step["isStatic"].as_bool().unwrap(),
                ));
                last = Some(response);
            }
            other => panic!("unknown step {other}"),
        }
    }
    settle(&server, &fakes).await;
    drop(server);

    let mut failures = Vec::new();
    let expected_records = expected["records"].as_array().unwrap();
    assert_eq!(records.len(), expected_records.len(), "number of responses");
    let mut same = 0;
    for (want, got) in expected_records.iter().zip(&records) {
        let mut got = got.clone();
        // The uptime is normalised in the body, but its digits still count in Content-Length
        if want["body"].as_str().is_some_and(|b| b.contains("<uptime>")) {
            got["headers"]["content-length"] = want["headers"]["content-length"].clone();
        }
        let got = &got;
        if want == got {
            same += 1;
            continue;
        }
        let mut lines = vec![format!("FAIL {}", want["name"].as_str().unwrap())];
        if want["status"] != got["status"] {
            lines.push(format!("  status {} != {}", want["status"], got["status"]));
        }
        let (wh, gh) = (want["headers"].as_object().unwrap(), got["headers"].as_object().unwrap());
        for key in wh.keys().chain(gh.keys()).collect::<BTreeSet<_>>() {
            if wh.get(key) != gh.get(key) {
                lines.push(format!("  header {key}: {:?} != {:?}", wh.get(key), gh.get(key)));
            }
        }
        if want["body"] != got["body"] {
            lines.push(format!("  body {}", first_difference(want["body"].as_str().unwrap(), got["body"].as_str().unwrap())));
        }
        failures.push(lines.join("\n"));
    }
    println!("golden: {same}/{} responses identical to the recorded JS app", expected_records.len());

    let db = dump_database(&data_dir.join("gamereleases.sqlite"), &known);
    let upstream = summarize_log(&fakes.state.lock().unwrap().log);
    let mut mail_normalize = Normalizer::new(&known);
    let mut mails: Vec<Value> = fakes.state.lock().unwrap().mails.iter().map(|m| parse_mail(m, &mut mail_normalize)).collect();
    let to_key = |m: &Value| m["to"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect::<Vec<_>>().join(",");
    mails.sort_by_key(to_key);
    let checks: [(&str, Value, &Value); 5] = [
        ("database", db, &expected["db"]),
        ("upstream (IGDB/Twitch/discovery set)", upstream["background"].clone(), &expected["upstream"]["background"]),
        ("upstream (popularity ids)", upstream["popularityIds"].clone(), &expected["upstream"]["popularityIds"]),
        ("upstream (OIDC/YouTube in order)", upstream["interactive"].clone(), &expected["upstream"]["interactive"]),
        ("mails", Value::Array(mails), &expected["mails"]),
    ];
    for (label, actual, want) in checks {
        if &actual != want {
            let (a, b) = (serde_json::to_string_pretty(want).unwrap(), serde_json::to_string_pretty(&actual).unwrap());
            failures.push(format!("FAIL {label}\n  {}", first_difference(&a, &b)));
        } else {
            println!("PASS {label}");
        }
    }
    assert!(failures.is_empty(), "{} differences from the recorded JS behaviour:\n{}", failures.len(), failures.join("\n"));
}
