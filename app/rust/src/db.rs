// db.js: the same SQLite file, schema, migrations and queries as the JS app.
// A small pool hands out one connection per concurrent request; every connection uses WAL,
// foreign keys and a 5 s busy timeout like the JS app's single connection.

use rand::RngExt;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::clock::now_s;
use crate::events::{COMMON_PLATFORMS, HOTNESS_ORDER_SQL, POPULARITY_SQL, PRECISION_RANK, enabled_by_default, order_platforms};

/// The schema as the former JS server (db.js) created it, byte for byte, so new and existing
/// databases carry the same table definitions
pub const SCHEMA: &str = include_str!("schema.sql");
pub const DB_FILE: &str = "gamereleases.sqlite";

/// One card row; "" stands for SQL null in the text columns
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub cover: String,
    pub art: String,
    pub video: String,
    pub hypes: i64,
    pub day: String,
    pub precision: String,
    pub platforms: Vec<String>,
    pub popularity: f64,
    pub reminder_count: i64,
    pub reminded: i64,
    pub past_day: String,
    pub position: i64,
    pub next_day: String,
}

#[derive(Clone, Debug, Default)]
pub struct User {
    pub id: i64,
    pub sub: String,
    pub username: String,
    pub email: String,
    pub name: String,
    pub ics_token: String,
    pub email_notifications: i64,
    pub email_synced_at: Option<i64>,
    pub locale: String,
    pub view_profile: String,
    pub view_discovery: String,
    pub admin_until: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Person {
    pub id: i64,
    pub username: String,
}

/// A row of the people page
#[derive(Clone, Debug, Default)]
pub struct PersonRow {
    pub id: i64,
    pub username: String,
    pub reminder_count: i64,
    pub follower_count: i64,
    pub followed: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub id: i64,
    pub username: String,
    pub follower_count: i64,
    pub following_count: i64,
    pub followed: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Event {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub logo: String,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
    pub live_stream_url: String,
    pub game_count: i64,
}

#[derive(Clone, Debug, Default)]
pub struct MailGame {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub cover: String,
    pub platforms: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Recipient {
    pub user_id: i64,
    pub email: String,
    pub username: String,
    pub locale: String,
    pub games: Vec<MailGame>,
}

/// A game as mapped from IGDB (mapGame), ready for upsertGames
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewGame {
    pub id: i64,
    pub name: String,
    pub slug: Option<String>,
    pub url: Option<String>,
    pub hypes: i64,
    pub cover_image_id: Option<String>,
    pub art_image_id: Option<String>,
    pub video_id: Option<String>,
    pub releases: Vec<NewRelease>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewRelease {
    pub day: String,
    pub platform: String,
    pub precision: String,
}

/// An event as mapped from IGDB (mapEvent)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewEvent {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub logo_image_id: Option<String>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
    pub time_zone: Option<String>,
    pub live_stream_url: Option<String>,
    pub updated_at: Option<i64>,
    pub game_ids: Vec<i64>,
    pub video_ids: Vec<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PopularityScore {
    pub id: i64,
    pub visits: f64,
    pub want_to_play: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub games: i64,
    pub releases: i64,
    pub events: i64,
    pub users: i64,
    pub reminders: i64,
    pub follows: i64,
    pub sessions: i64,
    pub popularity: i64,
    pub details: i64,
}

#[derive(Clone, Debug, Default)]
pub struct LoginState {
    pub state: String,
    pub verifier: String,
    pub return_to: String,
    pub silent: bool,
}

/// newToken(): 24 random bytes, base64url
pub fn new_token() -> String {
    use base64::Engine;
    let bytes: [u8; 24] = rand::rng().random();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn text(row: &Row, i: usize) -> String {
    row.get::<_, Option<String>>(i).unwrap().unwrap_or_default()
}

fn split_platforms(v: Option<String>) -> Vec<String> {
    match v {
        Some(s) if !s.is_empty() => s.split('\u{1f}').map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// JS passes `null` for "no user"; ids start at 1
fn nullable(id: i64) -> Option<i64> {
    if id == 0 { None } else { Some(id) }
}

const USER_COLS: &str = "users.id, users.sub, users.username, users.email, users.name, users.ics_token, users.email_notifications, users.email_synced_at, users.locale, users.view_profile, users.view_discovery";

fn user_from(row: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        sub: row.get(1)?,
        username: row.get(2)?,
        email: text(row, 3),
        name: text(row, 4),
        ics_token: row.get(5)?,
        email_notifications: row.get(6)?,
        email_synced_at: row.get(7)?,
        locale: text(row, 8),
        view_profile: text(row, 9),
        view_discovery: text(row, 10),
        admin_until: 0,
    })
}

const GAME_COLS: &str = "g.id, g.name, g.url, g.cover_image_id, g.art_image_id, g.video_id, g.hypes";

/// Reads GAME_COLS starting at column `at`
fn game_from(row: &Row, at: usize) -> Game {
    Game {
        id: row.get(at).unwrap(),
        name: row.get(at + 1).unwrap(),
        url: text(row, at + 2),
        cover: text(row, at + 3),
        art: text(row, at + 4),
        video: text(row, at + 5),
        hypes: row.get(at + 6).unwrap(),
        ..Game::default()
    }
}

const EVENT_COLS: &str = "e.id, e.name, e.slug, e.logo_image_id, e.start_time, e.end_time, e.live_stream_url";

fn event_from(row: &Row) -> Event {
    Event {
        id: row.get(0).unwrap(),
        name: row.get(1).unwrap(),
        slug: row.get(2).unwrap(),
        logo: text(row, 3),
        start_time: row.get(4).unwrap(),
        end_time: row.get(5).unwrap(),
        live_stream_url: text(row, 6),
        game_count: 0,
    }
}

fn configure(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch("pragma journal_mode = wal; pragma foreign_keys = on; pragma busy_timeout = 5000;")?;
    db.set_prepared_statement_cache_capacity(128);
    Ok(())
}

fn columns(db: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = db.prepare(&format!("pragma table_info({table})"))?;
    st.query_map([], |r| r.get::<_, String>(1))?.collect()
}

/// openDatabase() of db.js: creates the directory and file, rebuilds a releases cache without
/// `precision`, creates missing tables and adds the columns introduced after the first release
pub fn migrate(db: &Connection) -> rusqlite::Result<()> {
    let release_columns = columns(db, "releases")?;
    if !release_columns.is_empty() && !release_columns.iter().any(|c| c == "precision") {
        db.execute_batch("drop table releases")?;
    }
    db.execute_batch(SCHEMA)?;
    let add_column = |table: &str, column: &str, definition: &str| -> rusqlite::Result<()> {
        if !columns(db, table)?.iter().any(|c| c == column) {
            db.execute_batch(&format!("alter table {table} add column {column} {definition}"))?;
        }
        Ok(())
    };
    add_column("users", "email_notifications", "integer not null default 1")?;
    add_column("users", "email_synced_at", "integer")?;
    add_column("login_states", "silent", "integer not null default 0")?;
    add_column("sessions", "admin_until", "integer not null default 0")?;
    add_column("users", "locale", "text")?;
    add_column("users", "view_profile", "text")?;
    add_column("users", "view_discovery", "text")?;
    Ok(())
}

/// Connection pool over one database file
pub struct Db {
    file: PathBuf,
    idle: Mutex<Vec<Store>>,
    me: std::sync::Weak<Db>,
}

pub struct PooledStore {
    store: Option<Store>,
    pool: Arc<Db>,
}

impl Deref for PooledStore {
    type Target = Store;
    fn deref(&self) -> &Store {
        self.store.as_ref().unwrap()
    }
}

impl Drop for PooledStore {
    fn drop(&mut self) {
        if let Some(store) = self.store.take() {
            // A panic inside a transaction must not leak it into the next request
            if !store.db.is_autocommit() {
                let _ = store.db.execute_batch("rollback");
            }
            let mut idle = self.pool.idle.lock().unwrap_or_else(|e| e.into_inner());
            if idle.len() < 32 {
                idle.push(store);
            }
        }
    }
}

impl Db {
    /// Opens (and migrates) `<data_dir>/gamereleases.sqlite`
    pub fn open(data_dir: &Path) -> rusqlite::Result<Arc<Db>> {
        std::fs::create_dir_all(data_dir).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let file = data_dir.join(DB_FILE);
        let first = Connection::open(&file)?;
        configure(&first)?;
        migrate(&first)?;
        Ok(Arc::new_cyclic(|me| Db { file, idle: Mutex::new(vec![Store { db: first }]), me: me.clone() }))
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn get(self: &Arc<Self>) -> PooledStore {
        self.get_ref()
    }

    /// A pooled connection (the pool keeps a handle to itself for the return trip)
    pub fn get_ref(&self) -> PooledStore {
        let idle = self.idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let store = idle.unwrap_or_else(|| {
            let db = Connection::open(&self.file).expect("opening the database");
            configure(&db).expect("configuring the database");
            Store { db }
        });
        PooledStore { store: Some(store), pool: self.me.upgrade().expect("pool alive") }
    }
}

pub struct Store {
    pub db: Connection,
}

impl Store {
    /// A write transaction like transaction() of db.js (immediate, since other connections may write)
    pub fn transaction<T>(&self, f: impl FnOnce() -> T) -> T {
        self.db.execute_batch("begin immediate").unwrap();
        let result = f();
        self.db.execute_batch("commit").unwrap();
        result
    }

    fn count(&self, sql: &str, args: impl rusqlite::Params) -> i64 {
        self.db.prepare_cached(sql).unwrap().query_row(args, |r| r.get(0)).unwrap()
    }

    /// Row counts for the admin page
    pub fn system_counts(&self) -> Counts {
        let count = |table: &str| self.count(&format!("select count(*) as n from {table}"), []);
        Counts {
            games: count("games"),
            releases: count("releases"),
            events: count("events"),
            users: count("users"),
            reminders: count("reminders"),
            follows: count("follows"),
            sessions: self.count("select count(*) as n from sessions where expires_at > ?", [now_s()]),
            popularity: count("game_popularity"),
            details: count("game_details"),
        }
    }

    pub fn get_meta(&self, key: &str) -> Option<String> {
        self.db.prepare_cached("select value from meta where key = ?").unwrap().query_row([key], |r| r.get::<_, Option<String>>(0)).optional().unwrap().flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) {
        self.db
            .prepare_cached("insert into meta (key, value) values (?, ?) on conflict(key) do update set value = excluded.value")
            .unwrap()
            .execute([key, value])
            .unwrap();
    }

    /// Salt for unsubscribe tokens, created once per installation (kept in the backed-up database)
    pub fn unsubscribe_salt(&self) -> String {
        if let Some(salt) = self.get_meta("unsubscribe_salt").filter(|s| !s.is_empty()) {
            return salt;
        }
        self.db.prepare_cached("insert or ignore into meta (key, value) values (?, ?)").unwrap().execute(["unsubscribe_salt", &new_token()]).unwrap();
        self.get_meta("unsubscribe_salt").unwrap_or_default()
    }

    // Users -----------------------------------------------------------------

    fn user_by_id(&self, id: i64) -> Option<User> {
        self.db.prepare_cached(&format!("select {USER_COLS} from users where id = ?")).unwrap().query_row([id], user_from).optional().unwrap()
    }

    pub fn upsert_user(&self, sub: &str, username: &str, email: Option<&str>, name: Option<&str>, locale: Option<&str>) -> User {
        let existing: Option<i64> = self.db.prepare_cached("select id from users where sub = ?").unwrap().query_row([sub], |r| r.get(0)).optional().unwrap();
        if let Some(id) = existing {
            self.db
                .prepare_cached("update users set email = ?, name = ?, locale = ?, email_synced_at = ? where id = ?")
                .unwrap()
                .execute(params![email, name, locale, now_s(), id])
                .unwrap();
            return self.user_by_id(id).unwrap();
        }
        // Usernames appear in calendar URLs, so they stay stable once assigned
        let mut candidate = username.to_string();
        let mut i = 2;
        while self.db.prepare_cached("select 1 from users where username = ?").unwrap().exists([&candidate]).unwrap() {
            candidate = format!("{username}-{i}");
            i += 1;
        }
        self.db
            .prepare_cached("insert into users (sub, username, email, name, locale, ics_token, email_synced_at, created_at) values (?, ?, ?, ?, ?, ?, ?, ?)")
            .unwrap()
            .execute(params![sub, candidate, email, name, locale, new_token(), now_s(), now_s()])
            .unwrap();
        self.user_by_id(self.db.last_insert_rowid()).unwrap()
    }

    pub fn get_user_by_username(&self, username: &str) -> Option<User> {
        self.db.prepare_cached(&format!("select {USER_COLS} from users where username = ?")).unwrap().query_row([username], user_from).optional().unwrap()
    }

    pub fn set_view_preference(&self, user_id: i64, scope: &str, view: &str) {
        let column = match scope {
            "profile" => "view_profile",
            "discovery" => "view_discovery",
            _ => panic!("Unknown view preference"),
        };
        assert!(view == "grid" || view == "month", "Unknown view preference");
        self.db.prepare_cached(&format!("update users set {column} = ? where id = ?")).unwrap().execute(params![view, user_id]).unwrap();
    }

    pub fn set_email_notifications(&self, user_id: i64, enabled: bool) {
        self.db.prepare_cached("update users set email_notifications = ? where id = ?").unwrap().execute(params![enabled as i64, user_id]).unwrap();
    }

    pub fn regenerate_ics_token(&self, user_id: i64) -> String {
        let token = new_token();
        self.db.prepare_cached("update users set ics_token = ? where id = ?").unwrap().execute(params![token, user_id]).unwrap();
        token
    }

    // Sessions --------------------------------------------------------------

    pub fn create_session(&self, user_id: i64, id_token: Option<&str>, ttl_seconds: i64, admin_until: i64) -> String {
        let id = new_token();
        self.db
            .prepare_cached("insert into sessions (id, user_id, id_token, expires_at, admin_until) values (?, ?, ?, ?, ?)")
            .unwrap()
            .execute(params![id, user_id, id_token, now_s() + ttl_seconds, admin_until])
            .unwrap();
        id
    }

    pub fn get_session_user(&self, session_id: &str) -> Option<User> {
        if session_id.is_empty() {
            return None;
        }
        self.db
            .prepare_cached(&format!(
                "select {USER_COLS}, sessions.admin_until from sessions join users on users.id = sessions.user_id
            where sessions.id = ? and sessions.expires_at > ?"
            ))
            .unwrap()
            .query_row(params![session_id, now_s()], |r| {
                let mut u = user_from(r)?;
                u.admin_until = r.get(11)?;
                Ok(u)
            })
            .optional()
            .unwrap()
    }

    pub fn delete_session(&self, session_id: &str) {
        self.db.prepare_cached("delete from sessions where id = ?").unwrap().execute([session_id]).unwrap();
    }

    pub fn save_login_state(&self, state: &str, verifier: &str, return_to: &str, silent: bool) {
        self.db.prepare_cached("delete from login_states where created_at < ?").unwrap().execute([now_s() - 600]).unwrap();
        self.db
            .prepare_cached("insert into login_states (state, verifier, return_to, silent, created_at) values (?, ?, ?, ?, ?)")
            .unwrap()
            .execute(params![state, verifier, return_to, silent as i64, now_s()])
            .unwrap();
    }

    /// Reads and deletes a pending login in one statement, so a state can only be used once
    pub fn take_login_state(&self, state: &str) -> Option<LoginState> {
        let row = self
            .db
            .prepare_cached("delete from login_states where state = ? returning state, verifier, return_to, silent, created_at")
            .unwrap()
            .query_row([state], |r| {
                Ok((LoginState { state: r.get(0)?, verifier: r.get(1)?, return_to: text(r, 2), silent: r.get::<_, i64>(3)? != 0 }, r.get::<_, i64>(4)?))
            })
            .optional()
            .unwrap();
        row.filter(|(_, created_at)| *created_at >= now_s() - 600).map(|(s, _)| s)
    }

    pub fn prune_sessions(&self) {
        self.db.prepare_cached("delete from sessions where expires_at <= ?").unwrap().execute([now_s()]).unwrap();
    }

    // Games -----------------------------------------------------------------

    pub fn all_platforms(&self) -> Vec<String> {
        let mut st = self.db.prepare_cached("select distinct platform from releases").unwrap();
        let mut platforms: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        if platforms.is_empty() {
            platforms = COMMON_PLATFORMS.iter().map(|s| s.to_string()).collect();
        }
        order_platforms(platforms)
    }

    /// `user_id` 0: signed out, the defaults
    pub fn platform_preferences(&self, user_id: i64, platforms: &[String]) -> Vec<String> {
        if user_id == 0 {
            return platforms.iter().filter(|p| enabled_by_default(p)).cloned().collect();
        }
        let known: HashSet<String> = {
            let mut st = self.db.prepare_cached("select platform from user_platform_preferences where user_id = ?").unwrap();
            st.query_map([user_id], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        // Only new choices are written (insert or ignore), so the common case needs no write lock
        if platforms.iter().any(|p| !known.contains(p)) {
            self.transaction(|| {
                let mut insert = self.db.prepare_cached("insert or ignore into user_platform_preferences values (?, ?, ?)").unwrap();
                for p in platforms {
                    insert.execute(params![user_id, p, enabled_by_default(p) as i64]).unwrap();
                }
            });
        }
        let mut st = self.db.prepare_cached("select platform from user_platform_preferences where user_id = ? and enabled = 1").unwrap();
        let enabled: HashSet<String> = st.query_map([user_id], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        platforms.iter().filter(|p| enabled.contains(*p)).cloned().collect()
    }

    pub fn save_platform_preferences(&self, user_id: i64, platforms: &[String], selected: &[String]) {
        let enabled: HashSet<&String> = selected.iter().collect();
        self.transaction(|| {
            let mut save = self
                .db
                .prepare_cached("insert into user_platform_preferences values (?, ?, ?) on conflict(user_id, platform) do update set enabled = excluded.enabled")
                .unwrap();
            for p in platforms {
                save.execute(params![user_id, p, enabled.contains(p) as i64]).unwrap();
            }
        });
    }

    pub fn popularity_game_ids(&self, cold_only: bool) -> Vec<i64> {
        let sql = format!(
            "select g.id from games g {} order by g.id",
            if cold_only { "left join game_popularity p on p.game_id = g.id where p.game_id is null" } else { "" }
        );
        let mut st = self.db.prepare_cached(&sql).unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    pub fn save_popularity(&self, scores: &[PopularityScore], timestamp: &str) {
        self.transaction(|| {
            let mut save = self
                .db
                .prepare_cached(
                    "insert into game_popularity values (?, ?, ?, ?)
            on conflict(game_id) do update set visits = excluded.visits, want_to_play = excluded.want_to_play, refreshed_at = excluded.refreshed_at",
                )
                .unwrap();
            for s in scores {
                save.execute(params![s.id, s.visits, s.want_to_play, timestamp]).unwrap();
            }
        });
    }

    pub fn upsert_games(&self, games: &[NewGame]) {
        self.transaction(|| {
            let mut upsert = self
                .db
                .prepare_cached(
                    "insert into games (id, name, slug, url, cover_image_id, art_image_id, video_id, hypes, updated_at)
            values (?, ?, ?, ?, ?, ?, ?, ?, ?)
            on conflict(id) do update set name = excluded.name, slug = excluded.slug, url = excluded.url,
                cover_image_id = excluded.cover_image_id, art_image_id = excluded.art_image_id,
                video_id = excluded.video_id, hypes = excluded.hypes, updated_at = excluded.updated_at",
                )
                .unwrap();
            let mut clear = self.db.prepare_cached("delete from releases where game_id = ?").unwrap();
            let mut insert = self.db.prepare_cached("insert or ignore into releases (game_id, day, platform, precision) values (?, ?, ?, ?)").unwrap();
            for g in games {
                upsert.execute(params![g.id, g.name, g.slug, g.url, g.cover_image_id, g.art_image_id, g.video_id, g.hypes, now_s()]).unwrap();
                clear.execute([g.id]).unwrap();
                for r in &g.releases {
                    let precision = if r.precision.is_empty() { "day" } else { &r.precision };
                    insert.execute(params![g.id, r.day, r.platform, precision]).unwrap();
                }
            }
        });
    }

    pub fn tracked_game_ids(&self) -> Vec<i64> {
        let mut st = self.db.prepare_cached("select distinct game_id from reminders").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    /// Release cards for a day range, one per game and day, with the viewer's reminder state
    /// (`platforms` None: no filter)
    pub fn releases_between(&self, from_day: &str, to_day: &str, user_id: i64, platforms: Option<&[String]>) -> Vec<Game> {
        if platforms.is_some_and(|p| p.is_empty()) {
            return Vec::new();
        }
        let filter = match platforms {
            Some(p) => format!(
                // Per row via the primary key (game_id, day, ...); an `r.game_id in (select ... where p.day = r.day)`
                // re-read every release of that day for every row, quadratic on days with many estimates
                "and exists(select 1 from releases p where p.game_id = r.game_id and p.day = r.day and p.precision = r.precision and p.platform in ({}))",
                placeholders(p.len())
            ),
            None => String::new(),
        };
        let sql = format!(
            "select r.day, r.precision, {GAME_COLS}, group_concat(r.platform, char(31)) as platforms,
                {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from releases r join games g on g.id = r.game_id left join game_popularity pop on pop.game_id = g.id
            where r.day >= ? and r.day <= ? {filter}
            group by r.day, r.precision, g.id
            order by r.day asc, {PRECISION_RANK}, {HOTNESS_ORDER_SQL}"
        );
        let mut args: Vec<Value> = vec![nullable(user_id).into(), from_day.to_string().into(), to_day.to_string().into()];
        args.extend(platforms.unwrap_or_default().iter().map(|p| Value::from(p.clone())));
        let mut st = self.db.prepare_cached(&sql).unwrap();
        st.query_map(params_from_iter(args), |r| {
            let mut g = game_from(r, 2);
            g.day = r.get(0)?;
            g.precision = r.get(1)?;
            g.platforms = split_platforms(r.get(9)?);
            g.popularity = r.get(10)?;
            g.reminder_count = r.get(11)?;
            g.reminded = r.get(12)?;
            Ok(g)
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    /// The furthest release day stored ("" without releases)
    pub fn last_release_day(&self) -> String {
        self.db.query_row("select max(day) as day from releases", [], |r| r.get::<_, Option<String>>(0)).unwrap().unwrap_or_default()
    }

    pub fn first_release_day(&self) -> String {
        self.db.query_row("select min(day) as day from releases", [], |r| r.get::<_, Option<String>>(0)).unwrap().unwrap_or_default()
    }

    /// Most anticipated upcoming games (each listed once, on its next release day)
    pub fn hot_releases(&self, from_day: &str, to_day: &str, user_id: i64, platforms: Option<&[String]>, limit: i64) -> Vec<Game> {
        if platforms.is_some_and(|p| p.is_empty()) {
            return Vec::new();
        }
        let filter = match platforms {
            Some(p) => format!("and r.platform in ({})", placeholders(p.len())),
            None => String::new(),
        };
        let sql = format!(
            "with next as (
                select r.game_id, min(r.day) as day from releases r where r.day >= ? and r.day <= ? {filter} group by r.game_id
            )
            select next.day, {GAME_COLS},
                (select r.precision from releases r where r.game_id = g.id and r.day = next.day order by {PRECISION_RANK} limit 1) as precision,
                (select group_concat(platform, char(31)) from releases r where r.game_id = g.id and r.day = next.day
                    and r.precision = (select r.precision from releases r where r.game_id = g.id and r.day = next.day order by {PRECISION_RANK} limit 1)) as platforms,
                {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from next join games g on g.id = next.game_id left join game_popularity pop on pop.game_id = g.id
            order by {HOTNESS_ORDER_SQL} limit ?"
        );
        let mut args: Vec<Value> = vec![from_day.to_string().into(), to_day.to_string().into()];
        args.extend(platforms.unwrap_or_default().iter().map(|p| Value::from(p.clone())));
        args.push(nullable(user_id).into());
        args.push(limit.into());
        let mut st = self.db.prepare_cached(&sql).unwrap();
        st.query_map(params_from_iter(args), |r| {
            let mut g = game_from(r, 1);
            g.day = r.get(0)?;
            g.precision = text(r, 8);
            g.platforms = split_platforms(r.get(9)?);
            g.popularity = r.get(10)?;
            g.reminder_count = r.get(11)?;
            g.reminded = r.get(12)?;
            Ok(g)
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    /// The user's reminders, each on its next release day (or past_day once released)
    pub fn user_reminders(&self, user_id: i64, today: &str) -> Vec<Game> {
        let sql = format!(
            "select {GAME_COLS},
                (select min(day) from releases r where r.game_id = g.id and r.day >= ?) as day,
                (select max(day) from releases r where r.game_id = g.id and r.day < ? and r.precision = 'day') as past_day,
                {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                1 as reminded
            from reminders m join games g on g.id = m.game_id left join game_popularity pop on pop.game_id = g.id
            where m.user_id = ?
            order by day is null, day asc, past_day desc, {HOTNESS_ORDER_SQL}"
        );
        let mut games: Vec<Game> = {
            let mut st = self.db.prepare_cached(&sql).unwrap();
            st.query_map(params![today, today, user_id], |r| {
                let mut g = game_from(r, 0);
                g.day = text(r, 7);
                g.past_day = text(r, 8);
                g.popularity = r.get(9)?;
                g.reminder_count = r.get(10)?;
                g.reminded = r.get(11)?;
                Ok(g)
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        for g in &mut games {
            let upcoming = g.day.clone();
            let day = if upcoming.is_empty() { g.past_day.clone() } else { upcoming.clone() };
            self.with_next_release(g, &day);
            g.day = upcoming;
        }
        games
    }

    /// Adds the precision and platforms of the game's release on `day` (exact before estimates)
    pub fn with_next_release(&self, g: &mut Game, day: &str) {
        g.precision = String::new();
        g.platforms = Vec::new();
        g.day = day.to_string();
        if day.is_empty() {
            return;
        }
        let mut st = self
            .db
            .prepare_cached(&format!("select r.platform, r.precision from releases r where r.game_id = ? and r.day = ?
            order by {PRECISION_RANK}, r.platform"))
            .unwrap();
        let mut rows = st.query(params![g.id, day]).unwrap();
        let mut first = true;
        while let Some(r) = rows.next().unwrap() {
            let platform: String = r.get(0).unwrap();
            let precision: String = r.get(1).unwrap();
            if first {
                g.precision = precision.clone();
                first = false;
            }
            if precision == g.precision {
                g.platforms.push(platform);
            }
        }
    }

    /// Search results, hottest first, each shown with its next release (or its latest one when all are past)
    pub fn games_by_ids(&self, ids: &[i64], user_id: i64, today: &str) -> Vec<Game> {
        if ids.is_empty() {
            return Vec::new();
        }
        let sql = format!(
            "select {GAME_COLS},
                coalesce((select min(day) from releases r where r.game_id = g.id and r.day >= ?),
                         (select max(day) from releases r where r.game_id = g.id)) as next_day,
                {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from games g left join game_popularity pop on pop.game_id = g.id
            where g.id in ({})
            order by {HOTNESS_ORDER_SQL}",
            placeholders(ids.len())
        );
        let mut args: Vec<Value> = vec![today.to_string().into(), nullable(user_id).into()];
        args.extend(ids.iter().map(|id| Value::from(*id)));
        let mut games: Vec<Game> = {
            let mut st = self.db.prepare(&sql).unwrap();
            st.query_map(params_from_iter(args), |r| {
                let mut g = game_from(r, 0);
                g.next_day = text(r, 7);
                g.popularity = r.get(8)?;
                g.reminder_count = r.get(9)?;
                g.reminded = r.get(10)?;
                Ok(g)
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        for g in &mut games {
            let day = g.next_day.clone();
            self.with_next_release(g, &day);
        }
        games
    }

    /// Names of cached games by id (gamesByIds(ids).map(name) in events.js)
    pub fn game_names(&self, ids: &[i64]) -> HashMap<i64, String> {
        let mut out = HashMap::new();
        let mut st = self.db.prepare_cached("select name from games where id = ?").unwrap();
        for id in ids {
            if let Some(name) = st.query_row([id], |r| r.get::<_, String>(0)).optional().unwrap() {
                out.insert(*id, name);
            }
        }
        out
    }

    pub fn platforms_in_use(&self, from_day: &str) -> Vec<String> {
        let mut st = self
            .db
            .prepare_cached("select platform, count(distinct game_id) as games from releases where day >= ? group by platform order by games desc")
            .unwrap();
        st.query_map([from_day], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    pub fn search_local(&self, text_query: &str, limit: i64) -> Vec<i64> {
        let mut escaped = String::new();
        for c in text_query.chars() {
            if matches!(c, '\\' | '%' | '_') {
                escaped.push('\\');
            }
            escaped.push(c);
        }
        let pattern = format!("%{escaped}%");
        let sql = format!(
            "select g.id, {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count
            from games g left join game_popularity pop on pop.game_id = g.id
            where g.name like ? escape '\\' order by {HOTNESS_ORDER_SQL} limit ?"
        );
        let mut st = self.db.prepare_cached(&sql).unwrap();
        st.query_map(params![pattern, limit], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    pub fn game_exists(&self, game_id: i64) -> bool {
        self.db.prepare_cached("select 1 from games where id = ?").unwrap().exists([game_id]).unwrap()
    }

    // Reminders -------------------------------------------------------------

    pub fn set_reminder(&self, user_id: i64, game_id: i64, enabled: bool) -> i64 {
        if enabled {
            self.db
                .prepare_cached("insert or ignore into reminders (user_id, game_id, created_at) values (?, ?, ?)")
                .unwrap()
                .execute(params![user_id, game_id, now_s()])
                .unwrap();
        } else {
            self.db.prepare_cached("delete from reminders where user_id = ? and game_id = ?").unwrap().execute(params![user_id, game_id]).unwrap();
        }
        self.count("select count(*) as count from reminders where game_id = ?", [game_id])
    }

    /// Calendar entries for a user's ICS feed
    pub fn user_release_days(&self, user_id: i64) -> Vec<Game> {
        let mut st = self
            .db
            .prepare_cached(
                "select r.day, g.id, g.name, g.url, group_concat(r.platform, char(31)) as platforms
            from reminders m join releases r on r.game_id = m.game_id and r.precision = 'day' join games g on g.id = m.game_id
            where m.user_id = ? group by r.day, g.id order by r.day",
            )
            .unwrap();
        st.query_map([user_id], |r| {
            Ok(Game { day: r.get(0)?, id: r.get(1)?, name: r.get(2)?, url: text(r, 3), platforms: split_platforms(r.get(4)?), ..Game::default() })
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    /// Reminders releasing on `day` that have not been emailed yet, grouped by user
    pub fn pending_notifications(&self, day: &str) -> Vec<Recipient> {
        let mut st = self
            .db
            .prepare_cached(
                "select u.id as user_id, u.email, u.name as user_name, u.username, u.locale,
                g.id as game_id, g.name, g.url, g.cover_image_id, group_concat(r.platform, char(31)) as platforms
            from reminders m join users u on u.id = m.user_id join releases r on r.game_id = m.game_id and r.day = ? and r.precision = 'day'
            join games g on g.id = m.game_id
            where u.email is not null and u.email != '' and u.email_notifications = 1
              and not exists (select 1 from notifications n where n.user_id = u.id and n.game_id = g.id and n.day = ?)
            group by u.id, g.id order by u.id, g.name",
            )
            .unwrap();
        let mut out: Vec<Recipient> = Vec::new();
        let mut rows = st.query(params![day, day]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            let user_id: i64 = r.get(0).unwrap();
            if out.last().map(|x| x.user_id) != Some(user_id) {
                out.push(Recipient { user_id, email: text(r, 1), username: text(r, 3), locale: text(r, 4), games: Vec::new() });
            }
            out.last_mut()
                .unwrap()
                .games
                .push(MailGame { id: r.get(5).unwrap(), name: text(r, 6), url: text(r, 7), cover: text(r, 8), platforms: split_platforms(r.get(9).unwrap()) });
        }
        out
    }

    pub fn mark_notified(&self, user_id: i64, game_ids: &[i64], day: &str) {
        self.transaction(|| {
            let mut insert = self.db.prepare_cached("insert or ignore into notifications (user_id, game_id, day, sent_at) values (?, ?, ?, ?)").unwrap();
            for game_id in game_ids {
                insert.execute(params![user_id, game_id, day, now_s()]).unwrap();
            }
        });
    }

    // People and follows ----------------------------------------------------

    pub fn users(&self, viewer_id: i64) -> Vec<PersonRow> {
        let mut st = self
            .db
            .prepare_cached(
                "select u.id, u.username, u.name,
                (select count(*) from reminders m where m.user_id = u.id) as reminder_count,
                (select count(*) from follows f where f.followee_id = u.id) as follower_count,
                exists(select 1 from follows f where f.follower_id = ? and f.followee_id = u.id) as followed
            from users u order by followed desc, lower(coalesce(u.name, u.username)), u.id",
            )
            .unwrap();
        st.query_map([nullable(viewer_id)], |r| {
            Ok(PersonRow { id: r.get(0)?, username: r.get(1)?, reminder_count: r.get(3)?, follower_count: r.get(4)?, followed: r.get(5)? })
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    pub fn profile(&self, username: &str, viewer_id: i64) -> Option<Profile> {
        self.db
            .prepare_cached(
                "select u.id, u.username, u.name,
                (select count(*) from follows f where f.followee_id = u.id) as follower_count,
                (select count(*) from follows f where f.follower_id = u.id) as following_count,
                exists(select 1 from follows f where f.follower_id = ? and f.followee_id = u.id) as followed
            from users u where u.username = ?",
            )
            .unwrap()
            .query_row(params![nullable(viewer_id), username], |r| {
                Ok(Profile { id: r.get(0)?, username: r.get(1)?, follower_count: r.get(3)?, following_count: r.get(4)?, followed: r.get(5)? })
            })
            .optional()
            .unwrap()
    }

    fn people(&self, sql: &str, id: i64) -> Vec<Person> {
        let mut st = self.db.prepare_cached(sql).unwrap();
        st.query_map([id], |r| Ok(Person { id: r.get(0)?, username: r.get(1)? })).unwrap().map(Result::unwrap).collect()
    }

    pub fn following(&self, user_id: i64) -> Vec<Person> {
        self.people(
            "select u.id, u.username, u.name from follows f join users u on u.id = f.followee_id
            where f.follower_id = ? order by lower(coalesce(u.name, u.username))",
            user_id,
        )
    }

    pub fn followers(&self, user_id: i64) -> Vec<Person> {
        self.people(
            "select u.id, u.username, u.name from follows f join users u on u.id = f.follower_id
            where f.followee_id = ? order by lower(coalesce(u.name, u.username))",
            user_id,
        )
    }

    pub fn set_follow(&self, follower_id: i64, followee_id: i64, enabled: bool) -> bool {
        if follower_id == followee_id {
            return false;
        }
        if enabled {
            self.db
                .prepare_cached("insert or ignore into follows (follower_id, followee_id, created_at) values (?, ?, ?)")
                .unwrap()
                .execute(params![follower_id, followee_id, now_s()])
                .unwrap();
        } else {
            self.db.prepare_cached("delete from follows where follower_id = ? and followee_id = ?").unwrap().execute(params![follower_id, followee_id]).unwrap();
        }
        enabled
    }

    /// Applies each configured (follower, followee) username pair once both users exist
    pub fn apply_default_follows(&self, pairs: &[(String, String)]) -> usize {
        let mut applied = 0;
        for (follower, followee) in pairs {
            if self.db.prepare_cached("select 1 from default_follows_applied where follower = ? and followee = ?").unwrap().exists([follower, followee]).unwrap() {
                continue;
            }
            let (Some(from), Some(to)) = (self.get_user_by_username(follower), self.get_user_by_username(followee)) else { continue };
            if from.id == to.id {
                continue;
            }
            self.transaction(|| {
                self.set_follow(from.id, to.id, true);
                self.db
                    .prepare_cached("insert into default_follows_applied (follower, followee, applied_at) values (?, ?, ?)")
                    .unwrap()
                    .execute(params![follower, followee, now_s()])
                    .unwrap();
            });
            applied += 1;
        }
        applied
    }

    /// A user's reminders as seen by `viewer_id` (bells show the viewer's own state)
    pub fn profile_games(&self, owner_id: i64, viewer_id: i64, today: &str) -> Vec<Game> {
        let mut games = self.user_reminders(owner_id, today);
        for g in &mut games {
            g.reminded = if viewer_id == owner_id {
                1
            } else if viewer_id != 0 {
                self.db.prepare_cached("select 1 from reminders where user_id = ? and game_id = ?").unwrap().exists(params![viewer_id, g.id]).unwrap() as i64
            } else {
                0
            };
        }
        games
    }

    // Events ----------------------------------------------------------------

    pub fn upsert_event(&self, e: &NewEvent) {
        self.db
            .prepare_cached(
                "insert into events (id, name, slug, description, logo_image_id, start_time, end_time, time_zone, live_stream_url, igdb_updated_at, refreshed_at)
            values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            on conflict(id) do update set name = excluded.name, slug = excluded.slug, description = excluded.description,
                logo_image_id = excluded.logo_image_id, start_time = excluded.start_time, end_time = excluded.end_time,
                time_zone = excluded.time_zone, live_stream_url = excluded.live_stream_url,
                igdb_updated_at = excluded.igdb_updated_at, refreshed_at = excluded.refreshed_at",
            )
            .unwrap()
            .execute(params![e.id, e.name, e.slug, e.description, e.logo_image_id, e.start_time, e.end_time, e.time_zone, e.live_stream_url, e.updated_at, now_s()])
            .unwrap();
    }

    /// `entries` are (game_id, video_id) in airing order; games must already be cached
    pub fn set_event_games(&self, event_id: i64, entries: &[(i64, Option<String>)]) {
        self.transaction(|| {
            self.db.prepare_cached("delete from event_games where event_id = ?").unwrap().execute([event_id]).unwrap();
            let mut insert = self.db.prepare_cached("insert or ignore into event_games (event_id, game_id, position, video_id) values (?, ?, ?, ?)").unwrap();
            for (index, (game_id, video_id)) in entries.iter().enumerate() {
                if self.game_exists(*game_id) {
                    insert.execute(params![event_id, game_id, index as i64 + 1, video_id]).unwrap();
                }
            }
        });
    }

    pub fn get_event(&self, slug: &str) -> Option<Event> {
        self.db.prepare_cached(&format!("select {EVENT_COLS} from events e where slug = ?")).unwrap().query_row([slug], |r| Ok(event_from(r))).optional().unwrap()
    }

    pub fn event_igdb_updated_at(&self, event_id: i64) -> Option<i64> {
        self.db
            .prepare_cached("select igdb_updated_at from events where id = ?")
            .unwrap()
            .query_row([event_id], |r| r.get::<_, Option<i64>>(0))
            .optional()
            .unwrap()
            .flatten()
    }

    /// Oldest first, events without a start time last
    pub fn list_events(&self, since: i64) -> Vec<Event> {
        let mut st = self
            .db
            .prepare_cached(&format!(
                "select {EVENT_COLS}, (select count(*) from event_games eg where eg.event_id = e.id) as game_count
            from events e where coalesce(e.end_time, e.start_time) >= ? or e.start_time is null
            order by e.start_time is null, e.start_time asc, e.name"
            ))
            .unwrap();
        st.query_map([since], |r| {
            let mut e = event_from(r);
            e.game_count = r.get(7)?;
            Ok(e)
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    pub fn live_events(&self, now_unix: i64) -> Vec<Event> {
        let mut st = self
            .db
            .prepare_cached(&format!(
                "select {EVENT_COLS} from events e where start_time is not null and end_time is not null and start_time <= ? and end_time >= ?"
            ))
            .unwrap();
        st.query_map([now_unix, now_unix], |r| Ok(event_from(r))).unwrap().map(Result::unwrap).collect()
    }

    /// Cards for an event in airing order, each with its next release (or latest past one)
    pub fn event_games(&self, event_id: i64, user_id: i64, today: &str) -> Vec<Game> {
        let sql = format!(
            "select g.id, g.name, g.url, g.cover_image_id, g.art_image_id, coalesce(eg.video_id, g.video_id) as video_id, g.hypes, eg.position,
                coalesce((select min(day) from releases r where r.game_id = g.id and r.day >= ?),
                         (select max(day) from releases r where r.game_id = g.id)) as next_day,
                {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count,
                exists(select 1 from reminders m where m.game_id = g.id and m.user_id = ?) as reminded
            from event_games eg join games g on g.id = eg.game_id left join game_popularity pop on pop.game_id = g.id
            where eg.event_id = ? order by eg.position"
        );
        let mut games: Vec<Game> = {
            let mut st = self.db.prepare_cached(&sql).unwrap();
            st.query_map(params![today, nullable(user_id), event_id], |r| {
                let mut g = game_from(r, 0);
                g.position = r.get(7)?;
                g.next_day = text(r, 8);
                g.popularity = r.get(9)?;
                g.reminder_count = r.get(10)?;
                g.reminded = r.get(11)?;
                Ok(g)
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        for g in &mut games {
            let day = g.next_day.clone();
            self.with_next_release(g, &day);
        }
        games
    }

    /// For each game, the people `user_id` follows who have a reminder for it
    pub fn friends_by_game(&self, user_id: i64) -> HashMap<i64, Vec<Person>> {
        let mut out: HashMap<i64, Vec<Person>> = HashMap::new();
        if user_id == 0 {
            return out;
        }
        let mut st = self
            .db
            .prepare_cached(
                "select m.game_id, u.id, u.username, u.name from follows f
            join reminders m on m.user_id = f.followee_id join users u on u.id = f.followee_id
            where f.follower_id = ? order by lower(coalesce(u.name, u.username))",
            )
            .unwrap();
        let mut rows = st.query([user_id]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            out.entry(r.get(0).unwrap()).or_default().push(Person { id: r.get(1).unwrap(), username: r.get(2).unwrap() });
        }
        out
    }

    /// The cached modal details (JSON as stored by the JS app) and when they were fetched
    pub fn game_details(&self, game_id: i64) -> Option<(serde_json::Value, i64)> {
        let row: Option<(String, i64)> = self
            .db
            .prepare_cached("select details, fetched_at from game_details where game_id = ?")
            .unwrap()
            .query_row([game_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .unwrap();
        row.map(|(details, fetched_at)| (serde_json::from_str(&details).unwrap_or(serde_json::Value::Null), fetched_at))
    }

    pub fn save_game_details(&self, game_id: i64, details: &serde_json::Value) {
        self.db
            .prepare_cached(
                "insert into game_details (game_id, details, fetched_at) values (?, ?, ?)
            on conflict(game_id) do update set details = excluded.details, fetched_at = excluded.fetched_at",
            )
            .unwrap()
            .execute(params![game_id, details.to_string(), now_s()])
            .unwrap();
    }

    /// Every game with its popularity and reminder count (popscore/ranking benchmark)
    pub fn ranking_rows(&self) -> Vec<Game> {
        let mut st = self
            .db
            .prepare_cached(&format!(
                "select g.id, g.name, g.hypes, {POPULARITY_SQL} as popularity,
                (select count(*) from reminders m where m.game_id = g.id) as reminder_count
                from games g left join game_popularity pop on pop.game_id = g.id"
            ))
            .unwrap();
        st.query_map([], |r| Ok(Game { id: r.get(0)?, name: r.get(1)?, hypes: r.get(2)?, popularity: r.get(3)?, reminder_count: r.get(4)?, ..Game::default() }))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
}
