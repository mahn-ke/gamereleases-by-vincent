// server.js: every route, middleware, cookie and header of the Express app, in the same order.
// `handle` turns one parsed request into one response; `serve` puts it behind hyper/axum.

use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::auth::{Auth, Completion, safe_return_path};
use crate::clock::{now_ms, now_s};
use crate::config::Config;
use crate::db::{Db, Game, Person, User};
use crate::events::is_showcase;
use crate::express::{BodyError, Req, Res, cookie, decode_uri_component, encode_url, match_route, parse_body, parse_cookies, under};
use crate::feeds::{build_calendar, unsubscribe_token};
use crate::html::{Query, encode_uri_component, form_encode, parse_int_js};
use crate::i18n::{Translator, translator};
use crate::igdb::Igdb;
use crate::popscore::{PopScore, RefreshResult};
use crate::sync::Sync;
use crate::eventsync::EventSync;
use crate::timeutil::{add_days, day_in_berlin, estimate_start, is_day, timestamp_in_berlin};
use crate::views::{self, Ctx, ProfileOpts, SharedEntry};

const CSP: &str = "default-src 'self'; img-src 'self' https://images.igdb.com data:; frame-src https://www.youtube-nocookie.com; style-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";
const SESSION_COOKIE: &str = "gr_session";
const SESSION_TTL_SECONDS: i64 = 30 * 24 * 60 * 60;
const CALENDAR_DAYS: i64 = 14;
const EVENT_LOOKBACK_DAYS: i64 = 400;
const RECENT_EVENT_DAYS: i64 = 7;
const DETAILS_MAX_AGE_SECONDS: f64 = 24.0 * 60.0 * 60.0;
const THUMBNAIL_CACHE_SIZE: usize = 300;
const VIEW_COOKIE_SECONDS: i64 = 365 * 24 * 60 * 60;
const ADMIN_REQUIRED: &str = "Realm administration role required; log in again if your role or token changed.";

pub struct App {
    pub config: Config,
    pub db: Arc<Db>,
    pub igdb: Arc<Igdb>,
    pub auth: Arc<Auth>,
    pub popscore: Option<Arc<PopScore>>,
    pub sync: Option<Arc<Sync>>,
    pub events: Option<Arc<EventSync>>,
    pub http: reqwest::Client,
    thumbnails: Mutex<VecDeque<(String, Vec<u8>)>>,
    started: Instant,
    started_ms: i64,
}

impl App {
    pub fn new(parts: AppParts) -> App {
        views::init_assets();
        let AppParts { config, db, igdb, auth, popscore, sync, events, http } = parts;
        App { config, db, igdb, auth, popscore, sync, events, http, thumbnails: Mutex::new(VecDeque::new()), started: Instant::now(), started_ms: now_ms() }
    }

    fn secure_cookies(&self) -> bool {
        self.config.base_url.starts_with("https://")
    }

    /// Signed-in users see their SSO language (or the configured default), everyone else English
    fn translator_for(&self, user: Option<&User>) -> Translator {
        match user {
            Some(u) if !u.locale.is_empty() => translator(&u.locale),
            Some(_) => translator(&self.config.default_user_locale),
            None => translator("en"),
        }
    }
}

/// What createApp() receives
pub struct AppParts {
    pub config: Config,
    pub db: Arc<Db>,
    pub igdb: Arc<Igdb>,
    pub auth: Arc<Auth>,
    pub popscore: Option<Arc<PopScore>>,
    pub sync: Option<Arc<Sync>>,
    pub events: Option<Arc<EventSync>>,
    pub http: reqwest::Client,
}

/// A message page: status, title and text keys, and the navigation entry to highlight
struct Msg<'a>(u16, &'a str, &'a str, &'a str);

/// An error that reaches the Express error handler
#[derive(Debug)]
pub struct HttpError {
    pub status: u16,
    pub message: String,
}

impl HttpError {
    fn bad_request(message: &str) -> HttpError {
        HttpError { status: 400, message: message.into() }
    }
    fn internal(message: impl Into<String>) -> HttpError {
        HttpError { status: 500, message: message.into() }
    }
}

type Result<T> = std::result::Result<T, HttpError>;

/// The session middleware's results
struct Session {
    id: Option<String>,
    user: Option<User>,
    is_admin: bool,
}

/// Extra context fields (`context(req, extra)`)
struct Extra<'a> {
    view: &'a str,
    title: String,
    from_null: bool,
}

fn extra(view: &str) -> Extra<'_> {
    Extra { view, title: String::new(), from_null: false }
}

fn extra_nofrom(view: &str) -> Extra<'_> {
    Extra { view, title: String::new(), from_null: true }
}

/// String.prototype.trim()
fn js_trim(s: &str) -> &str {
    let ws = |c: char| matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}');
    s.trim_matches(ws)
}

/// Number(text) for route params: an integer value, or None (NaN or fractional)
fn js_integer(text: &str) -> Option<i64> {
    let t = js_trim(text);
    if t.is_empty() {
        return Some(0);
    }
    let radix = |prefix: &str, radix: u32| t.strip_prefix(prefix).or_else(|| t.strip_prefix(&prefix.to_uppercase())).map(|digits| i64::from_str_radix(digits, radix).ok());
    if let Some(v) = radix("0x", 16).or_else(|| radix("0o", 8)).or_else(|| radix("0b", 2)) {
        return v;
    }
    if t.contains(['x', 'X', '_']) || t.starts_with("0x") {
        return None;
    }
    let value: f64 = t.parse().ok().filter(|_| !t.eq_ignore_ascii_case("inf") && !t.eq_ignore_ascii_case("infinity") && !t.eq_ignore_ascii_case("nan"))?;
    (value.is_finite() && value.fract() == 0.0 && value.abs() < 9.0e15).then_some(value as i64)
}

/// Timing-safe comparison of two tokens
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// platformsFrom(): a list of 1-100 character strings (at most 1000), deduplicated
fn platforms_from(value: Option<&Value>) -> Result<Vec<String>> {
    let invalid = || HttpError::bad_request("Invalid platform selection");
    let values: Vec<&Value> = match value {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().collect(),
        Some(other) => vec![other],
    };
    if values.len() > 1000 {
        return Err(invalid());
    }
    let mut out: Vec<String> = Vec::new();
    for v in values {
        let s = v.as_str().filter(|s| !s.is_empty() && s.encode_utf16().count() <= 100).ok_or_else(invalid)?;
        if !out.iter().any(|p| p == s) {
            out.push(s.to_string());
        }
    }
    Ok(out)
}

/// The query string values as the JS query parser exposes them: a string or an array
fn query_value(query: &Query, key: &str) -> Option<Value> {
    query.get(key).map(|vals| if vals.len() == 1 { Value::String(vals[0].clone()) } else { Value::Array(vals.iter().cloned().map(Value::String).collect()) })
}

/// googleCalendarUrl(): Google Calendar subscribes to the webcal:// form of a public feed
pub fn google_calendar_url(ics_url: &str) -> String {
    let webcal = if let Some(rest) = ics_url.strip_prefix("https:") {
        format!("webcal:{rest}")
    } else if let Some(rest) = ics_url.strip_prefix("http:") {
        format!("webcal:{rest}")
    } else {
        ics_url.to_string()
    };
    format!("https://calendar.google.com/calendar/r?cid={}", encode_uri_component(&webcal))
}

fn person(user: &User) -> Person {
    Person { id: user.id, username: user.username.clone() }
}

fn user_id(s: &Session) -> i64 {
    s.user.as_ref().map(|u| u.id).unwrap_or(0)
}

fn valid_view(v: &str) -> bool {
    v == "grid" || v == "month"
}

impl App {
    fn context(&self, req: &Req, s: &Session, x: Extra) -> Result<Ctx> {
        let today = day_in_berlin(now_s());
        let store = self.db.get();
        let last_sync = store.get_meta("last_sync");
        let all_platforms = store.all_platforms();
        let filter_override = req.query.has("platform") || req.query.is("filtered", "1");
        let platforms = if filter_override { platforms_from(query_value(&req.query, "platform").as_ref())? } else { store.platform_preferences(user_id(s), &all_platforms) };
        let cookies = parse_cookies(&req.header("cookie").unwrap_or_default()).map_err(|_| HttpError::internal("URI malformed"))?;
        let view_of = |scope: &str| {
            let saved = match &s.user {
                Some(u) => if scope == "profile" { u.view_profile.clone() } else { u.view_discovery.clone() },
                None => cookie(&cookies, &format!("gr_view_{scope}")).unwrap_or("").to_string(),
            };
            if valid_view(&saved) { saved } else { "grid".to_string() }
        };
        let layout = req.query.single("layout").filter(|l| valid_view(l)).map(str::to_string);
        let t = self.translator_for(s.user.as_ref());
        let sync_note = if last_sync.is_some() { String::new() } else { t.s(if self.igdb.configured() { "firstSyncRunning" } else { "igdbNotConfigured" }) };
        Ok(Ctx {
            view_profile: view_of("profile"),
            view_discovery: layout.unwrap_or_else(|| view_of("discovery")),
            t,
            user: s.user.clone(),
            friends_by_game: store.friends_by_game(user_id(s)),
            is_admin: s.is_admin,
            from: if x.from_null { String::new() } else { today.clone() },
            today,
            path: req.original_url.clone(),
            query: req.query.clone(),
            base_path: req.path.clone(),
            platforms,
            filter_override,
            all_platforms,
            sync_note,
            view: x.view.to_string(),
            title: x.title,
            top_title: String::new(),
        })
    }

    /// Pages go straight to the SSO login and come back afterwards; Ok(None) = signed in
    fn require_user(&self, req: &Req, s: &Session, res: &mut Res, message_key: &str) -> Result<bool> {
        if s.user.is_some() {
            return Ok(true);
        }
        if self.auth.configured() && req.method == "GET" {
            res.redirect(req, 302, &format!("/login?return={}", encode_uri_component(&safe_return_path(Some(&req.original_url)))));
            return Ok(false);
        }
        let ctx = self.context(req, s, extra("reminders"))?;
        res.status(401).send_html(views::message_page(&ctx, &ctx.t.s("logInRequired"), &ctx.t.s(message_key), 401));
        Ok(false)
    }

    fn message(&self, req: &Req, s: &Session, res: &mut Res, Msg(status, title_key, text_key, view): Msg) -> Result<()> {
        let ctx = self.context(req, s, extra(view))?;
        res.status(status).send_html(views::message_page(&ctx, &ctx.t.s(title_key), &ctx.t.s(text_key), 0));
        Ok(())
    }

    fn ics_url_for(&self, user: &User) -> String {
        format!("{}/{}/{}.ics", self.config.base_url, encode_uri_component(&user.username), user.ics_token)
    }

    /// Admin page data: sync state and progress, row counts (timestamps in Berlin time)
    fn system_status(&self) -> Value {
        let at = |v: &Value| match v.as_str() {
            Some(s) => timestamp_in_berlin(Some(s)).map(Value::String).unwrap_or(Value::Null),
            None => Value::Null,
        };
        let mut sync = match &self.sync {
            Some(s) => s.status(),
            None => json!({ "configured": self.igdb.configured(), "running": false, "progress": null, "lastSync": self.db.get().get_meta("last_sync"), "lastResult": null, "lastError": null, "nextRun": null }),
        };
        let last_sync = at(&sync["lastSync"]);
        sync["lastSync"] = last_sync;
        let next_run = at(&sync["nextRun"]);
        sync["nextRun"] = next_run;
        if sync["progress"].is_object() {
            let started = at(&sync["progress"]["startedAt"]);
            sync["progress"]["startedAt"] = started;
        }
        if sync["lastError"].is_object() {
            let when = at(&sync["lastError"]["at"]);
            sync["lastError"]["at"] = when;
        }
        let mut events = match &self.events {
            Some(e) => e.status(),
            None => json!({ "configured": self.igdb.configured(), "running": false, "progress": null, "lastSync": self.db.get().get_meta("last_event_sync") }),
        };
        let last_event_sync = at(&events["lastSync"]);
        events["lastSync"] = last_event_sync;
        let c = self.db.get().system_counts();
        json!({
            "sync": sync,
            "events": events,
            "counts": { "games": c.games, "releases": c.releases, "events": c.events, "users": c.users, "reminders": c.reminders,
                "follows": c.follows, "sessions": c.sessions, "popularity": c.popularity, "details": c.details },
            "sso": self.auth.configured(),
            "uptimeSeconds": self.started.elapsed().as_secs_f64().round() as i64,
        })
    }

    fn unsubscribe_user(&self, username: &str, token: &str) -> Option<User> {
        let store = self.db.get();
        let user = store.get_user_by_username(username)?;
        if user.email.is_empty() || !same_token(&unsubscribe_token(&store.unsubscribe_salt(), &user.email), token) {
            return None;
        }
        Some(user)
    }

    fn unsubscribe_context(&self, req: &Req, s: &Session, user: Option<&User>) -> Result<Ctx> {
        let mut ctx = self.context(req, s, extra_nofrom(""))?;
        ctx.t = self.translator_for(user.or(s.user.as_ref()));
        ctx.title = ctx.t.s("unsubscribe");
        Ok(ctx)
    }

    /// express.static(PUBLIC_DIR, { maxAge: '1h' }) for the embedded files; None falls through
    fn serve_static(&self, req: &Req, res: &mut Res) -> Option<()> {
        if !req.is_get() || !under("/static", &req.path) {
            return None;
        }
        let rest = &req.path["/static".len()..];
        if rest.is_empty() {
            // The directory itself: serve-static redirects to the trailing slash
            let location = encode_url(&format!("{}/", req.path));
            let (path_part, query) = req.original_url.split_once('?').map(|(p, q)| (p, Some(q))).unwrap_or((&req.original_url, None));
            let _ = path_part;
            let location = match query {
                Some(q) => format!("{location}?{q}"),
                None => location,
            };
            let doc = format!(
                "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Redirecting</title>\n</head>\n<body>\n<pre>Redirecting to {}</pre>\n</body>\n</html>\n",
                crate::html::esc(&location)
            );
            res.set("Content-Type", "text/html; charset=UTF-8");
            res.set("Content-Security-Policy", "default-src 'none'");
            res.set("X-Content-Type-Options", "nosniff");
            res.set("Location", &location);
            res.redirect_raw(301, doc);
            return Some(());
        }
        let name = decode_uri_component(rest.strip_prefix('/')?)?;
        let asset = crate::assets::public(&name)?;
        let last_modified = chrono::DateTime::from_timestamp_millis(self.started_ms).unwrap().format("%a, %d %b %Y %H:%M:%S GMT").to_string();
        let etag = format!("W/\"{:x}-{}\"", asset.bytes.len(), crate::assets::version(asset.name));
        res.set("Accept-Ranges", "bytes");
        res.set("Cache-Control", "public, max-age=3600");
        res.set("Last-Modified", &last_modified);
        res.set("ETag", &etag);
        res.send_bytes(asset.content_type, asset.bytes.to_vec());
        Some(())
    }
}

/// One request through the middleware stack and routes of server.js
pub async fn handle(app: &App, req: Req, raw_body: &[u8], has_body: bool) -> Res {
    let mut res = Res::new();
    res.set("Content-Security-Policy", CSP);
    res.set("X-Content-Type-Options", "nosniff");
    res.set("Referrer-Policy", "same-origin");
    if app.serve_static(&req, &mut res).is_some() {
        return res.finish(&req);
    }
    let mut req = req;
    if has_body {
        match parse_body(req.header("content-type").as_deref(), raw_body) {
            Ok(body) => req.body = body,
            Err(BodyError { status, message }) => {
                eprintln!("Invalid request: {message}");
                res.status(status).send_text(&message);
                return res.finish(&req);
            }
        }
    }
    let session = match session(app, &req, &mut res) {
        Ok(s) => s,
        Err(_) => return final_handler(&req, res),
    };
    match route(app, &req, &session, &mut res).await {
        Ok(()) => res.finish(&req),
        Err(error) => error_handler(app, &req, &session, res, error),
    }
}

/// The session middleware; Err when the cookie header cannot be decoded
fn session(app: &App, req: &Req, res: &mut Res) -> std::result::Result<Session, crate::express::UriMalformed> {
    let cookies = parse_cookies(&req.header("cookie").unwrap_or_default())?;
    let id = cookie(&cookies, SESSION_COOKIE).filter(|v| !v.is_empty()).map(str::to_string);
    let user = id.as_deref().and_then(|id| app.db.get().get_session_user(id));
    let is_admin = user.as_ref().is_some_and(|u| (u.admin_until as f64) > now_ms() as f64 / 1000.0);
    if user.is_some() || req.path == "/reminders" || req.path == "/people" {
        res.set("Cache-Control", "private, no-store");
    }
    Ok(Session { id, user, is_admin })
}

/// Express's error handler: 400/413 as text, everything else as the 500 page
fn error_handler(app: &App, req: &Req, s: &Session, mut res: Res, error: HttpError) -> Res {
    if error.status == 400 || error.status == 413 {
        eprintln!("Invalid request: {}", error.message);
        res.status(error.status).send_text(&error.message);
        return res.finish(req);
    }
    eprintln!("Error: {}", error.message);
    match app.message(req, s, &mut res, Msg(500, "somethingWrong", "tryAgain", "")) {
        Ok(()) => res.finish(req),
        Err(_) => final_handler(req, res),
    }
}

/// finalhandler's plain 500 page, when even the error page fails
pub fn final_handler(req: &Req, mut res: Res) -> Res {
    let body = "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Error</title>\n</head>\n<body>\n<pre>Internal Server Error</pre>\n</body>\n</html>\n";
    res.set("Content-Security-Policy", "default-src 'none'");
    res.set("X-Content-Type-Options", "nosniff");
    res.set("Content-Type", "text/html; charset=utf-8");
    res.redirect_raw(500, body.to_string());
    res.finish(req)
}

/// The 500 page for a handler that panicked (an exception in a JS route)
pub fn panic_response(app: &App, req: &Req) -> Res {
    let mut res = Res::new();
    res.set("Content-Security-Policy", CSP);
    res.set("X-Content-Type-Options", "nosniff");
    res.set("Referrer-Policy", "same-origin");
    let s = match session(app, req, &mut res) {
        Ok(s) => s,
        Err(_) => return final_handler(req, res),
    };
    error_handler(app, req, &s, res, HttpError::internal("handler panicked"))
}

fn param(pattern: &str, req: &Req) -> Result<Option<Vec<String>>> {
    match_route(pattern, &req.path).map_err(|raw| HttpError::bad_request(&format!("Failed to decode param '{raw}'")))
}

async fn route(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    // State-changing requests must come from our own pages; unsubscribe links are authorized by
    // their token, and mail clients' one-click POSTs (RFC 8058) send no Origin
    if !matches!(req.method.as_str(), "GET" | "HEAD" | "OPTIONS") && !req.path.starts_with("/unsubscribe/") && req.header("origin").as_deref() != Some(app.config.base_url.as_str()) {
        res.status(403).send_text("Cross-origin request refused");
        return Ok(());
    }
    let get = req.is_get();
    let post = req.method == "POST";

    if get && param("/healthz", req)?.is_some() {
        let store = app.db.get();
        res.json(&json!({ "ok": true, "lastSync": store.get_meta("last_sync"), "lastEventSync": store.get_meta("last_event_sync"), "igdb": app.igdb.configured(), "sso": app.auth.configured() }));
        return Ok(());
    }
    if post && param("/filters", req)?.is_some() {
        return filters(app, req, s, res);
    }
    if get && param("/", req)?.is_some() {
        return calendar(app, req, s, res);
    }
    if post && param("/view", req)?.is_some() {
        return view_preference(app, req, s, res);
    }
    if get && param("/hot", req)?.is_some() {
        let mut ctx = app.context(req, s, extra("hot"))?;
        ctx.title = ctx.t.s("hot");
        let releases = app.db.get().hot_releases(&ctx.today, &add_days(&ctx.today, app.config.sync_days_ahead), user_id(s), Some(&ctx.platforms), 60);
        ctx.from = String::new();
        res.send_html(views::hot_page(&ctx, &releases));
        return Ok(());
    }
    if get && param("/search", req)?.is_some() {
        return search(app, req, s, res).await;
    }
    if get && param("/reminders", req)?.is_some() {
        if app.require_user(req, s, res, "logInForReminders")? {
            let user = s.user.as_ref().unwrap();
            res.redirect(req, 302, &format!("/u/{}", encode_uri_component(&user.username)));
        }
        return Ok(());
    }
    if post && let Some(p) = param("/u/:username/notifications", req)? {
        if !app.require_user(req, s, res, "logInForReminders")? {
            return Ok(());
        }
        let me = s.user.as_ref().unwrap();
        let Some(target) = app.db.get().get_user_by_username(&p[0]) else {
            res.status(404).send_text("Unknown user");
            return Ok(());
        };
        if target.id != me.id && !s.is_admin {
            res.status(403).send_text("Only admins can change other users' mails");
            return Ok(());
        }
        app.db.get().set_email_notifications(target.id, req.body_str("enabled") == Some("1"));
        let back = return_or(req, &format!("/u/{}", encode_uri_component(&target.username)));
        res.redirect(req, 303, &back);
        return Ok(());
    }
    if post && let Some(p) = param("/api/users/:username/notifications", req)? {
        res.set("Cache-Control", "no-store");
        let Some(me) = &s.user else {
            res.status(401).json(&json!({ "error": "Log in required" }));
            return Ok(());
        };
        let Some(target) = app.db.get().get_user_by_username(&p[0]) else {
            res.status(404).json(&json!({ "error": "Unknown user" }));
            return Ok(());
        };
        if target.id != me.id && !s.is_admin {
            res.status(403).json(&json!({ "error": "Only admins can change other users' mails" }));
            return Ok(());
        }
        let Some(enabled) = req.body_field("enabled").and_then(Value::as_bool) else {
            res.status(400).json(&json!({ "error": "enabled must be true or false" }));
            return Ok(());
        };
        app.db.get().set_email_notifications(target.id, enabled);
        res.json(&json!({ "username": target.username, "enabled": enabled }));
        return Ok(());
    }
    if get && param("/admin", req)?.is_some() {
        if !app.require_user(req, s, res, "logInForReminders")? {
            return Ok(());
        }
        if !s.is_admin {
            return app.message(req, s, res, Msg(403, "adminOnly", "adminOnlyText", "admin"));
        }
        let mut ctx = app.context(req, s, extra_nofrom("admin"))?;
        ctx.title = ctx.t.s("admin");
        ctx.top_title = ctx.title.clone();
        let popscore = app.popscore.as_ref().map(|p| p.status());
        res.send_html(views::admin_page(&ctx, &app.system_status(), popscore.as_ref()));
        return Ok(());
    }
    if under("/api/admin", &req.path) {
        res.set("Cache-Control", "no-store");
        if s.user.is_none() {
            res.status(401).json(&json!({ "error": "Log in required" }));
            return Ok(());
        }
        if !s.is_admin {
            res.status(403).json(&json!({ "error": ADMIN_REQUIRED }));
            return Ok(());
        }
        if get && param("/api/admin/status", req)?.is_some() {
            res.json(&app.system_status());
            return Ok(());
        }
        if get && param("/api/admin/status.html", req)?.is_some() {
            res.send_typed("text/html; charset=utf-8", views::admin_status_fragment(&app.system_status()));
            return Ok(());
        }
    }
    if under("/api/popscore", &req.path) {
        res.set("Cache-Control", "no-store");
        if s.user.is_none() {
            res.status(401).json(&json!({ "error": "Log in required" }));
            return Ok(());
        }
        if !s.is_admin {
            res.status(403).json(&json!({ "error": ADMIN_REQUIRED }));
            return Ok(());
        }
        let Some(popscore) = &app.popscore else {
            res.status(503).json(&json!({ "error": "Popularity refresh is unavailable" }));
            return Ok(());
        };
        if get && param("/api/popscore", req)?.is_some() {
            res.json(&popscore.status());
            return Ok(());
        }
        if post && param("/api/popscore/start", req)?.is_some() {
            match popscore.refresh() {
                RefreshResult::Unavailable => {
                    res.status(503).json(&json!({ "error": "IGDB is not configured" }));
                }
                result => {
                    res.status(if result == RefreshResult::Running { 409 } else { 202 }).json(&popscore.status());
                }
            }
            return Ok(());
        }
        if post && param("/api/popscore/cancel", req)?.is_some() {
            popscore.cancel();
            res.status(202).json(&popscore.status());
            return Ok(());
        }
    }
    if post && param("/reminders/ics/regenerate", req)?.is_some() {
        if app.require_user(req, s, res, "logInForReminders")? {
            let user = s.user.as_ref().unwrap();
            app.db.get().regenerate_ics_token(user.id);
            res.redirect(req, 303, &format!("/u/{}?calendar=new", encode_uri_component(&user.username)));
        }
        return Ok(());
    }
    if post && let Some(p) = param("/api/reminders/:gameId", req)? {
        let Some(user) = &s.user else {
            res.status(401).json(&json!({ "error": "Log in required" }));
            return Ok(());
        };
        let store = app.db.get();
        let Some(game_id) = js_integer(&p[0]).filter(|id| store.game_exists(*id)) else {
            res.status(404).json(&json!({ "error": "Unknown game" }));
            return Ok(());
        };
        let enabled = req.body_field("enabled") == Some(&Value::Bool(true));
        let count = store.set_reminder(user.id, game_id, enabled);
        res.json(&json!({ "gameId": game_id, "reminded": enabled, "count": count }));
        return Ok(());
    }
    if get && param("/events", req)?.is_some() {
        return events_list(app, req, s, res);
    }
    if get && let Some(p) = param("/events/:slug", req)? {
        let event = app.db.get().get_event(&p[0]).filter(|e| is_showcase(&e.name));
        let Some(event) = event else {
            return app.message(req, s, res, Msg(404, "eventNotFound", "eventUnknown", "events"));
        };
        let mut ctx = app.context(req, s, Extra { view: "events", title: event.name.clone(), from_null: true })?;
        ctx.top_title = ctx.t.s("events");
        let games = app.db.get().event_games(event.id, user_id(s), &ctx.today);
        res.send_html(views::event_page(&ctx, &event, &games, now_s()));
        return Ok(());
    }
    if get && param("/people", req)?.is_some() {
        if !app.require_user(req, s, res, "logInForPeople")? {
            return Ok(());
        }
        let mut ctx = app.context(req, s, extra_nofrom("people"))?;
        ctx.title = ctx.t.s("people");
        let people = app.db.get().users(user_id(s));
        res.send_html(views::people_page(&ctx, &people));
        return Ok(());
    }
    if get && let Some(p) = param("/u/:username", req)? {
        return profile(app, req, s, res, &p[0]);
    }
    if post && let Some(p) = param("/u/:username/follow", req)? {
        if !app.require_user(req, s, res, "logInToFollow")? {
            return Ok(());
        }
        let me = s.user.as_ref().unwrap();
        let Some(target) = app.db.get().get_user_by_username(&p[0]) else {
            res.status(404).send_text("Unknown user");
            return Ok(());
        };
        if target.id == me.id {
            res.status(400).send_text("You cannot follow yourself");
            return Ok(());
        }
        app.db.get().set_follow(me.id, target.id, req.body_str("enabled") == Some("1"));
        let back = return_or(req, &format!("/u/{}", encode_uri_component(&target.username)));
        res.redirect(req, 303, &back);
        return Ok(());
    }
    if (get || post) && let Some(p) = param("/unsubscribe/:username/:token", req)? {
        // No login needed: the link from the mail carries a token that never expires
        res.set("Cache-Control", "no-store");
        res.set("Referrer-Policy", "no-referrer");
        let Some(user) = app.unsubscribe_user(&p[0], &p[1]) else {
            let ctx = app.unsubscribe_context(req, s, None)?;
            res.status(404).send_html(views::message_page(&ctx, &ctx.t.s("linkInvalid"), &ctx.t.s("unsubscribeInvalid"), 0));
            return Ok(());
        };
        if post {
            app.db.get().set_email_notifications(user.id, false);
        }
        let ctx = app.unsubscribe_context(req, s, Some(&user))?;
        res.send_html(views::unsubscribe_page(&ctx, &user, &req.original_url, post));
        return Ok(());
    }
    if get && let Some(p) = param("/games/:id/detail", req)? {
        return game_detail(app, req, s, res, &p[0]).await;
    }
    if get && let Some(p) = param("/yt/:id.jpg", req)? {
        thumbnail(app, res, &p[0]).await;
        return Ok(());
    }
    if get && param("/login", req)?.is_some() {
        if !app.auth.configured() {
            return app.message(req, s, res, Msg(503, "loginUnavailable", "ssoNotConfigured", ""));
        }
        let return_to = safe_return_path(req.query.single("return"));
        let url = app.auth.login_url(&app.db, &return_to, false).await.map_err(HttpError::internal)?;
        res.redirect(req, 302, &url);
        return Ok(());
    }
    if get && param("/auth/refresh", req)?.is_some() {
        // Re-reads the SSO profile (e.g. a changed email) without a login screen
        let return_to = safe_return_path(req.query.single("return"));
        if !app.auth.configured() {
            res.redirect(req, 302, &return_to);
            return Ok(());
        }
        let url = app.auth.login_url(&app.db, &return_to, true).await.map_err(HttpError::internal)?;
        res.redirect(req, 302, &url);
        return Ok(());
    }
    if get && param("/auth/callback", req)?.is_some() {
        return callback(app, req, s, res).await;
    }
    if post && param("/logout", req)?.is_some() {
        if let Some(id) = &s.id {
            app.db.get().delete_session(id);
        }
        res.clear_cookie(SESSION_COOKIE);
        res.redirect(req, 303, "/");
        return Ok(());
    }
    if get && let Some(p) = param("/:username/:token.ics", req)? {
        // Public, unauthenticated calendar feed: the secret token is the credential
        let store = app.db.get();
        let Some(user) = store.get_user_by_username(&p[0]).filter(|u| same_token(&u.ics_token, &p[1])) else {
            res.status(404).send_text("Not found");
            return Ok(());
        };
        res.set("Cache-Control", "private, max-age=300");
        res.set("Referrer-Policy", "no-referrer");
        res.send_typed("text/calendar; charset=utf-8", build_calendar(&store.user_release_days(user.id), &user.username, &app.config.base_url, now_s()));
        return Ok(());
    }
    app.message(req, s, res, Msg(404, "notFound", "noSuchPage", ""))
}

/// safeReturnPath(req.body?.return || fallback)
fn return_or(req: &Req, fallback: &str) -> String {
    match req.body_field("return") {
        Some(Value::String(r)) if !r.is_empty() => safe_return_path(Some(r)),
        Some(v) if js_truthy(v) => "/".to_string(),
        _ => safe_return_path(Some(fallback)),
    }
}

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn filters(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let destination = req.body_str("destination").filter(|d| *d == "/" || *d == "/hot");
    let from = req.body_field("from").filter(|f| js_truthy(f));
    let Some(destination) = destination else {
        res.status(400).send_html("Invalid filter destination".into());
        return Ok(());
    };
    if from.is_some_and(|f| !f.as_str().is_some_and(is_day)) {
        res.status(400).send_html("Invalid filter destination".into());
        return Ok(());
    }
    let store = app.db.get();
    let catalog = store.all_platforms();
    let options = match req.body_field("option") {
        None | Some(Value::Null) => catalog.clone(),
        option => platforms_from(option)?,
    };
    let selected = if req.body_str("all") == Some("1") { options.clone() } else { platforms_from(req.body_field("platform"))? };
    if options.iter().any(|p| !catalog.contains(p)) || selected.iter().any(|p| !options.contains(p)) {
        res.status(400).send_html("Unknown platform".into());
        return Ok(());
    }
    if let Some(user) = &s.user {
        store.save_platform_preferences(user.id, &options, &selected);
    }
    let mut query: Vec<String> = Vec::new();
    if let Some(from) = from.and_then(Value::as_str) {
        query.push(format!("from={}", form_encode(from)));
    }
    if s.user.is_none() {
        query.push("filtered=1".into());
        query.extend(selected.iter().map(|p| format!("platform={}", form_encode(p))));
    }
    let target = if query.is_empty() { destination.to_string() } else { format!("{destination}?{}", query.join("&")) };
    res.redirect(req, 303, &target);
    Ok(())
}

fn calendar(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let mut ctx = app.context(req, s, extra("calendar"))?;
    if let Some(from) = req.query.single("from").filter(|f| is_day(f)) {
        ctx.from = from.to_string();
    }
    let store = app.db.get();
    if ctx.view_discovery == "month" {
        // The whole month around the chosen day; estimates are stored on their period's end but
        // shown on its first day, so look up to a year ahead
        let first = format!("{}-01", &ctx.from[0..7]);
        let last = add_days(&format!("{}-01", &add_days(&first, 31)[0..7]), -1);
        let releases: Vec<Game> = store
            .releases_between(&first, &add_days(&first, 366), user_id(s), Some(&ctx.platforms))
            .into_iter()
            .filter(|g| if g.precision.is_empty() || g.precision == "day" { g.day <= last } else { estimate_start(&g.precision, &g.day)[0..7] == first[0..7] })
            .collect();
        res.send_html(views::calendar_page(&ctx, &releases, 0, false, &first, "", ""));
        return Ok(());
    }
    let days = req.query.joined("days").and_then(|t| parse_int_js(&t)).filter(|n| *n != 0).unwrap_or(CALENDAR_DAYS).clamp(1, 62);
    let releases = store.releases_between(&ctx.from, &add_days(&ctx.from, days - 1), user_id(s), Some(&ctx.platforms));
    let show_all = req.query.is("all", "1");
    res.send_html(views::calendar_page(&ctx, &releases, days, show_all, "", &store.first_release_day(), &store.last_release_day()));
    Ok(())
}

/// Card or month view, saved per account (or in a cookie when signed out)
fn view_preference(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let scope = req.body_str("scope").filter(|v| *v == "profile" || *v == "discovery");
    let view = req.body_str("view").filter(|v| valid_view(v));
    let (Some(scope), Some(view)) = (scope, view) else {
        res.status(400).send_text("Unknown view");
        return Ok(());
    };
    match &s.user {
        Some(user) => app.db.get().set_view_preference(user.id, scope, view),
        None => {
            res.cookie(&format!("gr_view_{scope}"), view, VIEW_COOKIE_SECONDS, app.secure_cookies());
        }
    }
    let back = strip_layout(&safe_return_path(req.body_str("return")));
    res.redirect(req, 303, if back.is_empty() { "/" } else { &back });
    Ok(())
}

/// .replace(/([?&])layout=[^&]*&?/, '$1').replace(/[?&]$/, '')
fn strip_layout(path: &str) -> String {
    let mut out = path.to_string();
    for (i, c) in path.char_indices() {
        if (c == '?' || c == '&') && path[i + 1..].starts_with("layout=") {
            let start = i + 1;
            let mut end = start + "layout=".len();
            end += path[end..].find('&').unwrap_or(path.len() - end);
            if path[end..].starts_with('&') {
                end += 1;
            }
            out = format!("{}{}", &path[..start], &path[end..]);
            break;
        }
    }
    if out.ends_with('?') || out.ends_with('&') {
        out.pop();
    }
    out
}

async fn search(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let q: String = match req.query.single("q") {
        Some(text) => {
            let units: Vec<u16> = js_trim(text).encode_utf16().take(100).collect();
            String::from_utf16_lossy(&units)
        }
        None => String::new(),
    };
    let mut ctx = app.context(req, s, extra_nofrom("search"))?;
    ctx.title = ctx.t.s("search");
    let mut ids: Vec<i64> = Vec::new();
    let mut error = String::new();
    if !q.is_empty() {
        let found = if app.igdb.configured() {
            match app.igdb.search(&q).await {
                Ok(games) => {
                    app.db.get().upsert_games(&games);
                    if let Some(p) = &app.popscore {
                        p.request_cold();
                    }
                    Ok(games.iter().map(|g| g.id).collect())
                }
                Err(e) => Err(e),
            }
        } else {
            Ok(app.db.get().search_local(&q, 40))
        };
        ids = match found {
            Ok(ids) => ids,
            Err(e) => {
                eprintln!("Search failed: {e}");
                error = ctx.t.s("searchFailed");
                app.db.get().search_local(&q, 40)
            }
        };
    }
    let results = app.db.get().games_by_ids(&ids, user_id(s), &ctx.today);
    res.send_html(views::search_page(&ctx, &results, &q, &error));
    Ok(())
}

fn events_list(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let mut ctx = app.context(req, s, extra_nofrom("events"))?;
    ctx.title = ctx.t.s("events");
    // Current and upcoming events plus the last week; ?older=1 adds everything synced (400 days)
    let now = now_s();
    let show_older = req.query.is("older", "1");
    let recent_since = now - RECENT_EVENT_DAYS * 86400;
    let store = app.db.get();
    let all: Vec<_> = store.list_events(now - EVENT_LOOKBACK_DAYS * 86400).into_iter().filter(|e| is_showcase(&e.name)).collect();
    let recent = |e: &crate::db::Event| e.start_time.is_none_or(|start| start == 0) || e.end_time.or(e.start_time).unwrap() >= recent_since;
    let older = all.iter().filter(|e| !recent(e)).count();
    let list: Vec<_> = all.iter().filter(|e| show_older || recent(e)).collect();
    let synced = store.get_meta("last_event_sync").is_some_and(|v| !v.is_empty());
    res.send_html(views::events_page(&ctx, &list, now, app.igdb.configured(), synced, show_older, older));
    Ok(())
}

fn profile(app: &App, req: &Req, s: &Session, res: &mut Res, username: &str) -> Result<()> {
    let viewer_id = user_id(s);
    let store = app.db.get();
    let Some(profile) = store.profile(username, viewer_id) else {
        drop(store);
        return app.message(req, s, res, Msg(404, "notFound", "noSuchUser", "people"));
    };
    let own = viewer_id != 0 && viewer_id == profile.id;
    drop(store);
    let mut ctx = app.context(req, s, Extra { view: if own { "profile" } else { "people" }, title: profile.username.clone(), from_null: true })?;
    ctx.top_title = ctx.t.s(if own { "myProfile" } else { "people" });
    let store = app.db.get();
    let ics_url = if own { app.ics_url_for(s.user.as_ref().unwrap()) } else { String::new() };
    let games = store.profile_games(profile.id, viewer_id, &ctx.today);
    let following = store.following(profile.id);
    // Own profile: games shared with each person you follow; someone else's: games you both follow
    let people: Vec<Person> = if own { following.clone() } else { s.user.iter().map(person).collect() };
    let shared = people
        .into_iter()
        .map(|p| {
            let theirs: HashSet<i64> = store.user_reminders(p.id, &ctx.today).iter().map(|g| g.id).collect();
            SharedEntry { games: games.iter().filter(|g| theirs.contains(&g.id)).cloned().collect(), person: p }
        })
        .collect();
    // Mail settings: your own, or anyone's for admins (who edit the address in Keycloak's admin console)
    let mail_user = if own || s.is_admin { store.get_user_by_username(&profile.username) } else { None };
    let profile_path = format!("/u/{}", encode_uri_component(&profile.username));
    let opts = ProfileOpts {
        own,
        following,
        shared,
        account_url: if own && app.auth.configured() { app.auth.account_url(&profile_path) } else { String::new() },
        admin_url: match &mail_user {
            Some(u) if !own && app.auth.configured() => app.auth.admin_user_url(&u.sub).unwrap_or_default(),
            _ => String::new(),
        },
        calendar_regenerated: own && req.query.is("calendar", "new"),
        // Who follows someone is only visible to them and to admins
        followers: if own || s.is_admin { Some(store.followers(profile.id)) } else { None },
        google_calendar_url: if own { google_calendar_url(&ics_url) } else { String::new() },
        ics_url,
        mail_user,
    };
    res.send_html(views::profile_page(&ctx, &profile, &games, &opts));
    Ok(())
}

/// Game modal: details are fetched from IGDB on first view and refreshed daily; stale or missing
/// details are shown when IGDB is unreachable
async fn game_detail(app: &App, req: &Req, s: &Session, res: &mut Res, raw_id: &str) -> Result<()> {
    let ctx = app.context(req, s, extra_nofrom(""))?;
    let id = js_integer(raw_id);
    let game = id.and_then(|id| app.db.get().games_by_ids(&[id], user_id(s), &ctx.today).into_iter().next());
    let (Some(id), Some(game)) = (id, game) else {
        res.status(404).send_text("Unknown game");
        return Ok(());
    };
    let cached = app.db.get().game_details(id);
    let stale = cached.as_ref().is_none_or(|(_, fetched_at)| (*fetched_at as f64) < now_ms() as f64 / 1000.0 - DETAILS_MAX_AGE_SECONDS);
    let mut details = cached.map(|(details, _)| details);
    if app.igdb.configured() && stale {
        match app.igdb.game_details(id).await {
            Ok(Some(fresh)) => {
                app.db.get().save_game_details(id, &fresh);
                details = Some(fresh);
            }
            Ok(None) => {}
            Err(e) => eprintln!("Fetching details for game {id} failed: {e}"),
        }
    }
    res.send_html(views::game_detail_fragment(&ctx, &game, details.as_ref()));
    Ok(())
}

/// YouTube preview images through this server, so opening a modal doesn't contact Google
async fn thumbnail(app: &App, res: &mut Res, id: &str) {
    let valid = (6..=20).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    if !valid {
        res.end(404);
        return;
    }
    let cached = app.thumbnails.lock().unwrap().iter().find(|(k, _)| k == id).map(|(_, v)| v.clone());
    let image = match cached {
        Some(image) => image,
        None => {
            let url = format!("{}/vi/{id}/hqdefault.jpg", app.config.youtube_url);
            let fetched = match app.http.get(url).send().await {
                Ok(r) if r.status().is_success() => r.bytes().await.map(|b| Some(b.to_vec())),
                Ok(_) => Ok(None),
                Err(e) => Err(e),
            };
            match fetched {
                Ok(Some(bytes)) => {
                    let mut cache = app.thumbnails.lock().unwrap();
                    cache.push_back((id.to_string(), bytes.clone()));
                    if cache.len() > THUMBNAIL_CACHE_SIZE {
                        cache.pop_front();
                    }
                    bytes
                }
                Ok(None) => {
                    res.end(404);
                    return;
                }
                Err(e) => {
                    eprintln!("Fetching a video preview failed: {e}");
                    res.end(502);
                    return;
                }
            }
        }
    };
    res.set("Cache-Control", "public, max-age=86400");
    res.send_bytes("image/jpeg", image);
}

async fn callback(app: &App, req: &Req, s: &Session, res: &mut Res) -> Result<()> {
    let query = req.original_url.split_once('?').map(|(_, q)| q).unwrap_or("");
    match app.auth.complete(&app.db, &req.path, query).await {
        Ok(Completion::Interactive { return_to }) => {
            res.redirect(req, 302, &format!("/login?return={}", encode_uri_component(&safe_return_path(Some(&return_to)))));
        }
        Ok(Completion::Done { user, id_token, admin_until, return_to }) => {
            let user = *user;
            let store = app.db.get();
            if let Some(id) = &s.id {
                store.delete_session(id);
            }
            let session = store.create_session(user.id, id_token.as_deref(), SESSION_TTL_SECONDS, admin_until);
            res.cookie(SESSION_COOKIE, &session, SESSION_TTL_SECONDS, app.secure_cookies());
            res.redirect(req, 302, &safe_return_path(Some(&return_to)));
        }
        Err(message) => {
            eprintln!("Login failed: {message}");
            let ctx = app.context(req, s, extra(""))?;
            res.status(400).send_html(views::message_page(&ctx, &ctx.t.s("loginFailed"), &message, 401));
        }
    }
    Ok(())
}

// HTTP server --------------------------------------------------------------------------------

/// Builds the Req of a hyper request (body read separately)
pub fn request_from_parts(parts: &axum::http::request::Parts) -> Req {
    let original_url = parts.uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| "/".into());
    let (path, query) = original_url.split_once('?').unwrap_or((&original_url, ""));
    Req {
        method: parts.method.as_str().to_string(),
        path: path.to_string(),
        query: Query::parse(query),
        original_url: original_url.clone(),
        headers: parts.headers.iter().map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(),
        body: Value::Null,
    }
}

pub fn to_response(res: Res) -> axum::response::Response {
    let mut builder = axum::http::Response::builder().status(res.status);
    for (k, v) in &res.headers {
        if let Ok(value) = axum::http::HeaderValue::from_str(v) {
            builder = builder.header(k.as_str(), value);
        }
    }
    builder.body(axum::body::Body::from(res.body)).unwrap()
}

async fn entry(axum::extract::State(app): axum::extract::State<Arc<App>>, request: axum::extract::Request) -> axum::response::Response {
    let (parts, body) = request.into_parts();
    let req = request_from_parts(&parts);
    let has_body = parts.headers.contains_key(axum::http::header::CONTENT_LENGTH) || parts.headers.contains_key(axum::http::header::TRANSFER_ENCODING);
    // Bodies above the parsers' limits are refused by them; anything larger is cut off here
    let bytes = axum::body::to_bytes(body, 256 * 1024).await.unwrap_or_else(|_| axum::body::Bytes::from(vec![b' '; 256 * 1024]));
    let worker = {
        let app = app.clone();
        let req = req.clone();
        tokio::spawn(async move { handle(&app, req, &bytes, has_body).await })
    };
    let res = match worker.await {
        Ok(res) => res,
        Err(_) => panic_response(&app, &req),
    };
    to_response(res)
}

pub fn router(app: Arc<App>) -> axum::Router {
    axum::Router::new().fallback(entry).with_state(app)
}
