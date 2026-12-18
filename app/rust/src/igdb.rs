// igdb.js: IGDB (https://api-docs.igdb.com) via Twitch client credentials, with the same
// queries, mapping, paging, 300 ms request spacing and retry rules as the JS client.

use regex::Regex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::time::Duration;
use tokio::sync::Mutex;

use crate::cancel::{Cancel, or_cancel};
use crate::clock::now_ms;
use crate::config::IgdbConfig;
use crate::db::{NewEvent, NewGame, NewRelease, PopularityScore};
use crate::timeutil::{MONTHS_SHORT_EN, format_day};

pub const PAGE_SIZE: usize = 500;
const REQUEST_SPACING_MS: i64 = 300;

const GAME_FIELDS: &str = "name,slug,url,hypes,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id,release_dates.*,release_dates.platform.name,release_dates.platform.abbreviation";
const EVENT_FIELDS: &str = "name,slug,description,start_time,end_time,time_zone,live_stream_url,games,videos,event_logo.image_id,updated_at";

const PLATFORM_NAMES: [(&str, &str); 11] = [
    ("PC (Microsoft Windows)", "PC"),
    ("PlayStation 5", "PlayStation 5"),
    ("Xbox Series X|S", "Xbox Series X"),
    ("Nintendo Switch", "Switch"),
    ("Nintendo Switch 2", "Switch 2"),
    ("PlayStation 4", "PlayStation 4"),
    ("Xbox One", "Xbox One"),
    ("iOS", "iOS"),
    ("Android", "Android"),
    ("Mac", "Mac"),
    ("Linux", "Linux"),
];

#[derive(Debug, Clone, PartialEq)]
pub enum IgdbError {
    /// A message like the JS Error's
    Failed(String),
    /// The AbortSignal fired
    Aborted,
}

impl std::fmt::Display for IgdbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IgdbError::Failed(message) => f.write_str(message),
            IgdbError::Aborted => f.write_str("This operation was aborted"),
        }
    }
}

fn failed(message: impl Into<String>) -> IgdbError {
    IgdbError::Failed(message.into())
}

/// new Date(unix * 1000).toISOString().slice(0, 10)
pub fn utc_day(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0).map(|t| format_day(t.date_naive())).unwrap_or_default()
}

/// new Date(Date.UTC(year, month, 0)): the last day of the 1-based `month` (overflowing like JS)
pub fn last_day_of_month(year: i64, month: i64) -> String {
    let index = year * 12 + month; // first day of the following month
    let (y, m) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    let first = chrono::NaiveDate::from_ymd_opt(y as i32, m as u32, 1).unwrap();
    format_day(first - chrono::Duration::days(1))
}

/// estimateAnchor() of time.js: tentative releases sit on the last day of their period
pub fn estimate_anchor(precision: &str, year: i64, period: i64) -> String {
    match precision {
        "month" => last_day_of_month(year, period),
        "quarter" => last_day_of_month(year, period * 3),
        _ => format!("{year}-12-31"),
    }
}

fn is_integer(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0 && f.is_finite()).map(|f| f as i64)),
        _ => None,
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `date_format ?? category`: None stands for undefined
#[derive(Clone, Copy, Debug, PartialEq)]
enum Code {
    Undefined,
    Num(f64),
    Other,
}

fn date_code(release: &Value) -> Code {
    let pick = |key: &str| match release.get(key) {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.clone()),
    };
    match pick("date_format").or_else(|| pick("category")) {
        Some(Value::Number(n)) => Code::Num(n.as_f64().unwrap_or(f64::NAN)),
        Some(_) => Code::Other,
        // `null ?? null` is null, not undefined
        None if release.get("category").is_some_and(Value::is_null) => Code::Other,
        None => Code::Undefined,
    }
}

static DAY_HUMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z][a-z]{2} \d{1,2}, \d{4}$").unwrap());
static MONTH_HUMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Z][a-z]{2}) (\d{4})$").unwrap());
static QUARTER_HUMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Q([1-4]) (\d{4})$").unwrap());
static YEAR_HUMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4})$").unwrap());

/// releaseDay(): (day, precision) with tentative dates anchored to their period's end
pub fn release_day(release: &Value) -> Option<(String, &'static str)> {
    let code = date_code(release);
    let human = release.get("human").and_then(Value::as_str).map(|h| h.trim().to_string()).unwrap_or_default();
    let date = release.get("date").and_then(|d| d.as_f64());
    let fallback_year = date.and_then(|d| chrono::DateTime::from_timestamp_millis((d * 1000.0) as i64)).map(|t| t.format("%Y").to_string().parse::<i64>().unwrap());
    let year = release.get("y").and_then(number).filter(|y| *y != 0.0 && !y.is_nan()).map(|y| y as i64).or(fallback_year);
    let is = |n: f64| code == Code::Num(n);
    let undefined = code == Code::Undefined;
    let in_quarters = matches!(code, Code::Num(n) if (3.0..=6.0).contains(&n));

    if is(0.0) || (undefined && DAY_HUMAN.is_match(&human)) {
        return date.map(|d| (utc_day(d.floor() as i64), "day"));
    }
    if let Some(m) = MONTH_HUMAN.captures(&human)
        && let Some(index) = MONTHS_SHORT_EN.iter().position(|name| *name == &m[1])
        && (undefined || is(1.0))
    {
        return Some((estimate_anchor("month", m[2].parse().unwrap(), index as i64 + 1), "month"));
    }
    if let Some(m) = QUARTER_HUMAN.captures(&human)
        && (undefined || in_quarters)
    {
        return Some((estimate_anchor("quarter", m[2].parse().unwrap(), m[1].parse().unwrap()), "quarter"));
    }
    if let Some(m) = YEAR_HUMAN.captures(&human)
        && (undefined || is(2.0))
    {
        return Some((estimate_anchor("year", m[1].parse().unwrap(), 0), "year"));
    }
    let year = year?;
    // `human` missing or in an unexpected format: fall back to the numeric fields
    if is(1.0) {
        let month = release.get("m").and_then(number).filter(|m| *m != 0.0 && !m.is_nan()).map(|m| m as i64).or_else(|| {
            date.and_then(|d| chrono::DateTime::from_timestamp_millis((d * 1000.0) as i64)).map(|t| t.format("%m").to_string().parse::<i64>().unwrap())
        })?;
        return Some((estimate_anchor("month", year, month), "month"));
    }
    if let Code::Num(n) = code
        && (3.0..=6.0).contains(&n)
    {
        return Some((estimate_anchor("quarter", year, n as i64 - 2), "quarter"));
    }
    if is(2.0) {
        return Some((estimate_anchor("year", year, 0), "year"));
    }
    None
}

fn platform_name(platform: &Value) -> Option<String> {
    let object = platform.as_object()?;
    let name = object.get("name").and_then(|v| match v {
        Value::Null => None,
        other => Some(other),
    });
    if let Some(Value::String(n)) = name
        && let Some((_, short)) = PLATFORM_NAMES.iter().find(|(long, _)| long == n)
    {
        return Some(short.to_string());
    }
    let pick = |v: Option<&Value>| match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(other) => Some(other.to_string()),
    };
    pick(object.get("abbreviation")).or_else(|| pick(name))
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    match v.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// `raw.cover?.image_id ?? null`
fn image_id(v: Option<&Value>) -> Option<String> {
    v.and_then(|v| str_field(v, "image_id"))
}

/// mapGame()
pub fn map_game(raw: &Value) -> NewGame {
    let mut releases = Vec::new();
    let mut seen = HashSet::new();
    for release in raw.get("release_dates").and_then(Value::as_array).into_iter().flatten() {
        if !release.is_object() {
            continue;
        }
        let Some(platform) = release.get("platform").and_then(platform_name).filter(|p| !p.is_empty()) else { continue };
        let Some((day, precision)) = release_day(release) else { continue };
        if !seen.insert(format!("{day}|{platform}|{precision}")) {
            continue;
        }
        releases.push(NewRelease { day, platform, precision: precision.to_string() });
    }
    let first = |key: &str| raw.get(key).and_then(Value::as_array).and_then(|a| a.first());
    NewGame {
        id: raw.get("id").and_then(is_integer).unwrap_or(0),
        name: raw.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        slug: str_field(raw, "slug"),
        url: str_field(raw, "url"),
        hypes: raw.get("hypes").and_then(Value::as_f64).map(|h| h as i64).unwrap_or(0),
        cover_image_id: image_id(raw.get("cover")),
        art_image_id: image_id(first("artworks")).or_else(|| image_id(first("screenshots"))),
        video_id: first("videos").and_then(|v| str_field(v, "video_id")),
        releases,
    }
}

/// mapEvent()
pub fn map_event(raw: &Value) -> NewEvent {
    let id = raw.get("id").and_then(is_integer).unwrap_or(0);
    let ints = |key: &str| raw.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(is_integer).collect()).unwrap_or_default();
    let int = |key: &str| raw.get(key).and_then(Value::as_f64).map(|v| v as i64);
    NewEvent {
        id,
        name: raw.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        slug: str_field(raw, "slug").filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_string()),
        description: str_field(raw, "description"),
        logo_image_id: image_id(raw.get("event_logo")),
        start_time: int("start_time"),
        end_time: int("end_time"),
        time_zone: str_field(raw, "time_zone"),
        live_stream_url: str_field(raw, "live_stream_url"),
        updated_at: int("updated_at"),
        game_ids: ints("games"),
        video_ids: ints("videos"),
    }
}

/// A trailer by game_video ID
#[derive(Clone, Debug, PartialEq)]
pub struct GameVideo {
    pub id: i64,
    pub game_id: Option<i64>,
    pub video_id: Option<String>,
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace(['"', '\\'], " "))
}

static VALID_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").unwrap());

/// gameDetails() mapping: { summary, videos: [{ videoId, name }], images: [imageId], websites: [url] }
pub fn map_details(raw: &Value) -> Value {
    let valid = |v: Option<&Value>| v.and_then(Value::as_str).filter(|s| VALID_ID.is_match(s)).map(str::to_string);
    let list = |key: &str| raw.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let videos: Vec<Value> = list("videos")
        .iter()
        .filter_map(|v| valid(v.get("video_id")).map(|id| json!({ "videoId": id, "name": v.get("name").filter(|n| !n.is_null()).cloned().unwrap_or(Value::Null) })))
        .collect();
    let images: Vec<Value> = list("screenshots").iter().chain(list("artworks").iter()).filter_map(|i| valid(i.get("image_id"))).map(Value::String).collect();
    let websites: Vec<Value> = list("websites").iter().filter_map(|w| w.get("url").and_then(Value::as_str)).map(|u| Value::String(u.to_string())).collect();
    json!({
        "summary": raw.get("summary").and_then(Value::as_str).map(|s| Value::String(s.to_string())).unwrap_or(Value::Null),
        "videos": videos,
        "images": images,
        "websites": websites,
    })
}

struct Token {
    value: String,
    expires_at: i64,
}

pub struct Igdb {
    config: IgdbConfig,
    http: reqwest::Client,
    token: Mutex<Option<Token>>,
    /// Serialises admission like the JS promise chain; holds the time of the last request
    admission: Mutex<i64>,
}

impl Igdb {
    pub fn new(config: IgdbConfig, http: reqwest::Client) -> Igdb {
        Igdb { config, http, token: Mutex::new(None), admission: Mutex::new(0) }
    }

    pub fn configured(&self) -> bool {
        !self.config.client_id.is_empty() && !self.config.client_secret.is_empty()
    }

    async fn access_token(&self, force: bool, cancel: Option<&Cancel>) -> Result<String, IgdbError> {
        let mut token = self.token.lock().await;
        if !force
            && let Some(t) = token.as_ref()
            && now_ms() < t.expires_at
        {
            return Ok(t.value.clone());
        }
        let url = format!(
            "{}?{}",
            self.config.token_url,
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("client_id", &self.config.client_id)
                .append_pair("client_secret", &self.config.client_secret)
                .append_pair("grant_type", "client_credentials")
                .finish()
        );
        let response = or_cancel(cancel, self.http.post(url).send()).await.map_err(|_| IgdbError::Aborted)?.map_err(|e| failed(format!("fetch failed: {e}")))?;
        if !response.status().is_success() {
            return Err(failed(format!("Twitch token request failed with HTTP {}", response.status().as_u16())));
        }
        let body: Value = or_cancel(cancel, response.json()).await.map_err(|_| IgdbError::Aborted)?.map_err(|e| failed(e.to_string()))?;
        let value = body.get("access_token").and_then(Value::as_str).unwrap_or("").to_string();
        let expires_in = body.get("expires_in").and_then(Value::as_f64).unwrap_or(0.0);
        *token = Some(Token { value: value.clone(), expires_at: now_ms() + ((expires_in - 60.0).max(0.0) * 1000.0) as i64 });
        Ok(value)
    }

    /// At most one request per 300 ms, in arrival order; a cancelled waiter gives up its turn
    async fn admit(&self, cancel: Option<&Cancel>) -> Result<(), IgdbError> {
        let mut last = or_cancel(cancel, self.admission.lock()).await.map_err(|_| IgdbError::Aborted)?;
        let wait = *last + REQUEST_SPACING_MS - now_ms();
        if wait > 0 {
            or_cancel(cancel, tokio::time::sleep(Duration::from_millis(wait as u64))).await.map_err(|_| IgdbError::Aborted)?;
        }
        if cancel.is_some_and(Cancel::is_cancelled) {
            return Err(IgdbError::Aborted);
        }
        *last = now_ms();
        Ok(())
    }

    pub async fn query(&self, endpoint: &str, body: &str, cancel: Option<&Cancel>) -> Result<Value, IgdbError> {
        if !self.configured() {
            return Err(failed("IGDB is not configured (TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET)"));
        }
        let mut retried = false;
        loop {
            let token = self.access_token(retried, cancel).await?;
            self.admit(cancel).await?;
            let request = self
                .http
                .post(format!("{}/{endpoint}", self.config.api_url))
                .header("Client-ID", &self.config.client_id)
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept", "application/json")
                .header("Content-Type", "text/plain;charset=UTF-8")
                .body(body.to_string())
                .send();
            let response = or_cancel(cancel, request).await.map_err(|_| IgdbError::Aborted)?.map_err(|e| failed(format!("fetch failed: {e}")))?;
            let status = response.status().as_u16();
            if status == 401 && !retried {
                retried = true;
                continue;
            }
            if status == 429 && !retried {
                or_cancel(cancel, tokio::time::sleep(Duration::from_millis(1000))).await.map_err(|_| IgdbError::Aborted)?;
                retried = true;
                continue;
            }
            let text = or_cancel(cancel, response.text()).await.map_err(|_| IgdbError::Aborted)?.map_err(|e| failed(e.to_string()))?;
            if !(200..300).contains(&status) {
                // .slice(0, 300) counts UTF-16 code units
                let units: Vec<u16> = text.encode_utf16().take(300).collect();
                let excerpt = String::from_utf16_lossy(&units);
                return Err(failed(format!("IGDB {endpoint} failed with HTTP {status}: {excerpt}")));
            }
            return serde_json::from_str(&text).map_err(|e| failed(format!("Invalid JSON from IGDB {endpoint}: {e}")));
        }
    }

    fn page(value: Value, what: &str) -> Result<Vec<Value>, IgdbError> {
        match value {
            Value::Array(items) => Ok(items),
            _ => Err(failed(format!("Invalid IGDB {what} response"))),
        }
    }

    pub async fn popularity_by_ids(&self, ids: &[i64], cancel: Option<&Cancel>) -> Result<Vec<PopularityScore>, IgdbError> {
        let mut scores: Vec<PopularityScore> = ids.iter().map(|&id| PopularityScore { id, visits: 0.0, want_to_play: 0.0 }).collect();
        let index: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        for chunk in ids.chunks(PAGE_SIZE) {
            let mut seen = HashSet::new();
            let list = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let mut offset = 0;
            loop {
                let body = format!("fields game_id,popularity_type,value; where game_id = ({list}) & popularity_type = (1,2); sort id asc; limit {PAGE_SIZE}; offset {offset};");
                let page = match self.query("popularity_primitives", &body, cancel).await? {
                    Value::Array(items) => items,
                    _ => return Err(failed("Invalid IGDB popularity response")),
                };
                for row in &page {
                    let game_id = row.get("game_id").and_then(is_integer);
                    let kind = row.get("popularity_type").and_then(is_integer);
                    let value = row.get("value").and_then(|v| if v.is_number() { v.as_f64() } else { None });
                    let (Some(game_id), Some(kind), Some(value)) = (game_id, kind, value) else { return Err(failed("Invalid IGDB popularity primitive")) };
                    if !chunk.contains(&game_id) || !(kind == 1 || kind == 2) || !value.is_finite() || value < 0.0 || !seen.insert((game_id, kind)) {
                        return Err(failed("Invalid IGDB popularity primitive"));
                    }
                    let score = &mut scores[index[&game_id]];
                    if kind == 1 {
                        score.visits = value;
                    } else {
                        score.want_to_play = value;
                    }
                }
                if page.len() < PAGE_SIZE {
                    break;
                }
                offset += PAGE_SIZE;
            }
        }
        if cancel.is_some_and(Cancel::is_cancelled) {
            return Err(IgdbError::Aborted);
        }
        Ok(scores)
    }

    /// Games with at least one release date inside [from, to); `progress(fetched, total)`
    pub async fn games_releasing_between(&self, from: i64, to: i64, mut progress: impl FnMut(usize, Option<i64>)) -> Result<Vec<NewGame>, IgdbError> {
        let filter = format!("where release_dates.date >= {from} & release_dates.date < {to};");
        let total = match self.query("games/count", &filter, None).await {
            Ok(v) => v.get("count").and_then(is_integer),
            Err(_) => None,
        };
        let mut games = Vec::new();
        progress(0, total);
        let mut offset = 0;
        loop {
            let page = Self::page(self.query("games", &format!("fields {GAME_FIELDS}; {filter} sort id asc; limit {PAGE_SIZE}; offset {offset};"), None).await?, "games")?;
            games.extend(page.iter().map(map_game));
            progress(games.len(), total);
            if page.len() < PAGE_SIZE {
                return Ok(games);
            }
            offset += PAGE_SIZE;
        }
    }

    pub async fn games_by_ids(&self, ids: &[i64]) -> Result<Vec<NewGame>, IgdbError> {
        let mut games = Vec::new();
        for chunk in ids.chunks(PAGE_SIZE) {
            let list = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let page = Self::page(self.query("games", &format!("fields {GAME_FIELDS}; where id = ({list}); limit {PAGE_SIZE};"), None).await?, "games")?;
            games.extend(page.iter().map(map_game));
        }
        Ok(games)
    }

    pub async fn search(&self, text: &str) -> Result<Vec<NewGame>, IgdbError> {
        let page = Self::page(self.query("games", &format!("search {}; fields {GAME_FIELDS}; limit 40;", quote(text)), None).await?, "games")?;
        Ok(page.iter().map(map_game).collect())
    }

    /// Events starting at or after `since`, plus any without a start time yet
    pub async fn events(&self, since: i64) -> Result<Vec<NewEvent>, IgdbError> {
        let mut events = Vec::new();
        let mut offset = 0;
        loop {
            let body = format!("fields {EVENT_FIELDS}; where start_time >= {since} | start_time = null; sort id asc; limit {PAGE_SIZE}; offset {offset};");
            let page = Self::page(self.query("events", &body, None).await?, "events")?;
            events.extend(page.iter().map(map_event));
            if page.len() < PAGE_SIZE {
                return Ok(events);
            }
            offset += PAGE_SIZE;
        }
    }

    pub async fn event_by_id(&self, id: i64) -> Result<Option<NewEvent>, IgdbError> {
        let page = Self::page(self.query("events", &format!("fields {EVENT_FIELDS}; where id = {id};"), None).await?, "events")?;
        Ok(page.first().map(map_event))
    }

    pub async fn game_videos(&self, ids: &[i64]) -> Result<Vec<GameVideo>, IgdbError> {
        let mut videos = Vec::new();
        for chunk in ids.chunks(PAGE_SIZE) {
            let list = chunk.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let page = Self::page(self.query("game_videos", &format!("fields game,video_id,name; where id = ({list}); limit {PAGE_SIZE};"), None).await?, "game_videos")?;
            videos.extend(page.iter().map(|row| GameVideo {
                id: row.get("id").and_then(is_integer).unwrap_or(0),
                game_id: match row.get("game") {
                    Some(Value::Object(game)) => game.get("id").and_then(is_integer),
                    Some(other) => is_integer(other),
                    None => None,
                },
                video_id: str_field(row, "video_id"),
            }));
        }
        Ok(videos)
    }

    /// Summary and media for the game modal (None when IGDB does not know the game)
    pub async fn game_details(&self, id: i64) -> Result<Option<Value>, IgdbError> {
        let page = Self::page(
            self.query("games", &format!("fields summary,videos.video_id,videos.name,screenshots.image_id,artworks.image_id,websites.url; where id = {id};"), None).await?,
            "games",
        )?;
        Ok(page.first().map(map_details))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_game_keeps_dated_releases_with_readable_platform_names_and_skips_tbd() {
        let game = map_game(&json!({
            "id": 7, "name": "Ova Magica", "slug": "ova-magica", "url": "https://www.igdb.com/games/ova-magica", "hypes": 12,
            "cover": { "image_id": "co1" }, "artworks": [{ "image_id": "ar1" }], "videos": [{ "video_id": "yt1" }],
            "release_dates": [
                { "date": 1794614400, "date_format": 0, "human": "Nov 14, 2026", "platform": { "name": "PlayStation 5" } },
                { "date": 1794614400, "date_format": 0, "platform": { "name": "Xbox Series X|S" } },
                { "date": 1794614400, "date_format": 0, "platform": { "name": "PlayStation 5" } },
                { "date_format": 7, "human": "TBD", "platform": { "name": "PC (Microsoft Windows)" } },
                { "date": 1794614400, "date_format": 0, "platform": { "name": "Nintendo Switch", "abbreviation": "Switch" } },
                { "date": 1794614400, "date_format": 0, "platform": { "name": "Ouya", "abbreviation": "OUYA" } },
                { "date": 1794614400, "date_format": 0 }
            ]
        }));
        let platforms: Vec<&str> = game.releases.iter().map(|r| r.platform.as_str()).collect();
        assert_eq!(platforms, ["PlayStation 5", "Xbox Series X", "Switch", "OUYA"]);
        assert!(game.releases.iter().all(|r| r.day == "2026-11-14" && r.precision == "day"));
        assert_eq!(game.art_image_id.as_deref(), Some("ar1"));
        assert_eq!(game.video_id.as_deref(), Some("yt1"));
        let fallback = map_game(&json!({ "id": 8, "name": "x", "screenshots": [{ "image_id": "sc1" }] }));
        assert_eq!(fallback.art_image_id.as_deref(), Some("sc1"));
        assert_eq!(fallback.hypes, 0);
    }

    #[test]
    fn tentative_dates_anchor_to_the_last_day_of_their_period() {
        let day = |r: Value| release_day(&r);
        assert_eq!(day(json!({ "date_format": 1, "human": "Nov 2026" })), Some(("2026-11-30".into(), "month")));
        assert_eq!(day(json!({ "date_format": 1, "human": "Feb 2028" })), Some(("2028-02-29".into(), "month")));
        assert_eq!(day(json!({ "date_format": 6, "human": "Q4 2026" })), Some(("2026-12-31".into(), "quarter")));
        assert_eq!(day(json!({ "date_format": 3, "human": "Q1 2027" })), Some(("2027-03-31".into(), "quarter")));
        assert_eq!(day(json!({ "date_format": 2, "human": "2027" })), Some(("2027-12-31".into(), "year")));
        assert_eq!(day(json!({ "category": 1, "human": "Mar 2027" })), Some(("2027-03-31".into(), "month")));
        assert_eq!(day(json!({ "human": "Q2 2027" })), Some(("2027-06-30".into(), "quarter")));
        assert_eq!(day(json!({ "human": "Nov 14, 2026", "date": 1794614400 })), Some(("2026-11-14".into(), "day")));
        assert_eq!(day(json!({ "date_format": 1, "y": 2027, "m": 5 })), Some(("2027-05-31".into(), "month")));
        assert_eq!(day(json!({ "date_format": 4, "y": 2027 })), Some(("2027-06-30".into(), "quarter")));
        assert_eq!(day(json!({ "date_format": 7, "human": "TBD" })), None);
        assert_eq!(day(json!({ "date_format": 0 })), None);
    }

    #[test]
    fn events_and_details_map_like_js() {
        let e = map_event(&json!({ "id": 3, "name": "Xbox Showcase", "games": [1, 2.0, "x", 3.5], "videos": [9], "event_logo": { "image_id": "lg" } }));
        assert_eq!(e.slug, "3");
        assert_eq!(e.game_ids, [1, 2]);
        assert_eq!(e.logo_image_id.as_deref(), Some("lg"));
        let d = map_details(&json!({ "summary": "S", "videos": [{ "video_id": "ok-1", "name": "T" }, { "video_id": "bad id" }],
            "screenshots": [{ "image_id": "s1" }], "artworks": [{ "image_id": "a1" }, {}], "websites": [{ "url": "https://x.test" }, { "url": 3 }] }));
        assert_eq!(d.to_string(), r#"{"summary":"S","videos":[{"videoId":"ok-1","name":"T"}],"images":["s1","a1"],"websites":["https://x.test"]}"#);
        assert_eq!(quote("a \"b\" \\c"), "\"a  b   c\"");
    }
}
