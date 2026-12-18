//! The gamereleases server (formerly app/main.js): routes, pages, cookies, database, background jobs
//! and integrations, compatible with the data volume and sessions of the former JS server.

pub mod assets;
pub mod auth;
pub mod cancel;
pub mod clock;
pub mod config;
pub mod db;
pub mod devtools;
pub mod events;
pub mod eventsync;
pub mod express;
pub mod feeds;
pub mod html;
pub mod i18n;
pub mod igdb;
pub mod mail;
pub mod notify;
pub mod popscore;
pub mod server;
pub mod sync;
pub mod timeutil;
pub mod views;

use std::sync::Arc;

/// Everything main.js wires together
pub struct Services {
    pub app: Arc<server::App>,
    pub sync: Arc<sync::Sync>,
    pub events: Arc<eventsync::EventSync>,
    pub popscore: Arc<popscore::PopScore>,
    pub notifier: Arc<notify::Notifier>,
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().expect("HTTP client")
}

/// main.js up to (not including) listen() and the job start()s
pub fn build(config: config::Config) -> Result<Services, String> {
    let db = db::Db::open(&config.data_dir).map_err(|e| format!("Opening the database failed: {e}"))?;
    let http = http_client();
    let igdb = Arc::new(igdb::Igdb::new(config.igdb.clone(), http.clone()));
    let auth = Arc::new(auth::Auth::new(config.clone(), http.clone()));
    let popscore = popscore::PopScore::new(db.clone(), igdb.clone());
    let sync = Arc::new(sync::Sync::new(db.clone(), igdb.clone(), config.clone(), Some(popscore.clone())));
    let events = Arc::new(eventsync::EventSync::new(db.clone(), igdb.clone(), Some(popscore.clone())));
    let notifier = Arc::new(notify::Notifier::new(db.clone(), Some(sync.clone()), config.clone()));
    // Users who signed in before a pair was configured get it here; everyone else on their first login
    db.get().apply_default_follows(&config.default_follows);
    let app = Arc::new(server::App::new(server::AppParts {
        config,
        db,
        igdb,
        auth,
        popscore: Some(popscore.clone()),
        sync: Some(sync.clone()),
        events: Some(events.clone()),
        http,
    }));
    Ok(Services { app, sync, events, popscore, notifier })
}
