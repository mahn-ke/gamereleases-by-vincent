// The one clock of the server (Date.now() in the JS app). Tests and benchmarks may freeze it with
// GAMERELEASES_TEST_NOW_MS (milliseconds since the epoch), like the JS tests inject `clock`.

use std::sync::atomic::{AtomicI64, Ordering};

const UNSET: i64 = i64::MIN;
static FROZEN: AtomicI64 = AtomicI64::new(UNSET);

pub fn init_from_env() {
    if let Ok(value) = std::env::var("GAMERELEASES_TEST_NOW_MS")
        && let Ok(ms) = value.trim().parse::<i64>()
    {
        freeze(Some(ms));
    }
}

/// Freezes the clock at `ms` (or lets it run again with None)
pub fn freeze(ms: Option<i64>) {
    FROZEN.store(ms.unwrap_or(UNSET), Ordering::SeqCst);
}

pub fn is_frozen() -> bool {
    FROZEN.load(Ordering::SeqCst) != UNSET
}

/// Date.now()
pub fn now_ms() -> i64 {
    match FROZEN.load(Ordering::SeqCst) {
        UNSET => chrono::Utc::now().timestamp_millis(),
        ms => ms,
    }
}

/// Math.floor(Date.now() / 1000)
pub fn now_s() -> i64 {
    now_ms().div_euclid(1000)
}

/// new Date(ms).toISOString()
pub fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()).unwrap_or_default()
}

pub fn now_iso() -> String {
    iso(now_ms())
}

/// Date.parse() for the ISO timestamps this app writes; None when unparsable
pub fn parse_iso(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value).ok().map(|t| t.timestamp_millis())
}
