// config.js: the same environment variables, defaults and validation as the JS app

use std::path::PathBuf;

const SMTP_SECURITY_MODES: [&str; 3] = ["starttls", "force_tls", "off"];

#[derive(Clone, Debug, Default)]
pub struct Oidc {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub provider_name: String,
}

#[derive(Clone, Debug, Default)]
pub struct IgdbConfig {
    pub client_id: String,
    pub client_secret: String,
    /// https://api.igdb.com/v4 (GAMERELEASES_TEST_IGDB_URL points tests at a fake)
    pub api_url: String,
    /// https://id.twitch.tv/oauth2/token (GAMERELEASES_TEST_TWITCH_TOKEN_URL)
    pub token_url: String,
}

#[derive(Clone, Debug, Default)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub security: String,
    pub username: String,
    pub password: String,
    pub from: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub base_url: String,
    pub data_dir: PathBuf,
    pub time_zone: &'static str,
    pub oidc: Oidc,
    pub igdb: IgdbConfig,
    pub smtp: Smtp,
    pub default_follows: Vec<(String, String)>,
    pub default_user_locale: String,
    pub sync_days_back: i64,
    pub sync_days_ahead: i64,
    pub sync_interval_ms: u64,
    /// https://i.ytimg.com (GAMERELEASES_TEST_YOUTUBE_URL)
    pub youtube_url: String,
}

/// normalizeLocale() of i18n.js: "de-DE" -> "de", unknown -> None
pub fn normalize_locale(value: &str) -> Option<String> {
    let v = value.trim().to_ascii_lowercase();
    for lang in ["en", "de"] {
        if let Some(rest) = v.strip_prefix(lang)
            && (rest.is_empty() || rest.starts_with('-') || rest.starts_with('_'))
        {
            return Some(lang.to_string());
        }
    }
    None
}

/// "user001:user002,alice:bob": each follower username follows the followee once both exist
pub fn parse_default_follows(value: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for pair in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let parts: Vec<String> = pair.split(':').map(|n| n.trim().to_lowercase()).collect();
        if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
            return Err(format!("DEFAULT_FOLLOWS entry \"{pair}\" must look like follower:followee"));
        }
        out.push((parts[0].clone(), parts[1].clone()));
    }
    Ok(out)
}

/// new URL(value).origin
pub fn origin_of(value: &str) -> Result<String, String> {
    let url = url::Url::parse(value).map_err(|e| format!("Invalid URL {value}: {e}"))?;
    Ok(url.origin().ascii_serialization())
}

/// Number(value): "" -> default; invalid -> 0 like NaN would be unusable either way
fn number(value: Option<String>, default: u16) -> u16 {
    match value {
        Some(v) if !v.is_empty() => v.trim().parse().unwrap_or(0),
        _ => default,
    }
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        Self::load(|key| std::env::var(key).ok())
    }

    pub fn load(env: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let get = |key: &str| env(key).unwrap_or_default();
        let or = |key: &str, default: &str| env(key).filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string());
        let base_url = origin_of(&or("APP_BASE_URL", "https://gamereleases.by.vincent.mahn.ke"))?;
        let security = or("SMTP_SECURITY", "starttls").to_lowercase();
        if !SMTP_SECURITY_MODES.contains(&security.as_str()) {
            return Err(format!("SMTP_SECURITY must be one of {}", SMTP_SECURITY_MODES.join(", ")));
        }
        let data_dir = match env("DATA_DIR").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => std::env::current_dir().map_err(|e| e.to_string())?.join("data"),
        };
        Ok(Config {
            port: number(env("PORT"), 3000),
            base_url,
            data_dir,
            time_zone: "Europe/Berlin",
            oidc: Oidc {
                issuer: get("OAUTH_URL"),
                client_id: get("OAUTH_CLIENT_ID"),
                client_secret: get("OAUTH_CLIENT_SECRET"),
                provider_name: or("OAUTH_NAME", "SSO"),
            },
            igdb: IgdbConfig {
                client_id: get("TWITCH_CLIENT_ID"),
                client_secret: get("TWITCH_CLIENT_SECRET"),
                api_url: or("GAMERELEASES_TEST_IGDB_URL", "https://api.igdb.com/v4"),
                token_url: or("GAMERELEASES_TEST_TWITCH_TOKEN_URL", "https://id.twitch.tv/oauth2/token"),
            },
            smtp: Smtp {
                host: get("SMTP_HOST"),
                port: number(env("SMTP_PORT"), 587),
                security,
                username: get("SMTP_USERNAME"),
                password: get("SMTP_PASSWORD"),
                from: get("SMTP_FROM"),
            },
            default_follows: parse_default_follows(&get("DEFAULT_FOLLOWS"))?,
            default_user_locale: normalize_locale(&get("DEFAULT_USER_LOCALE")).unwrap_or_else(|| "en".into()),
            sync_days_back: 14,
            sync_days_ahead: 180,
            sync_interval_ms: 6 * 60 * 60 * 1000,
            youtube_url: or("GAMERELEASES_TEST_YOUTUBE_URL", "https://i.ytimg.com"),
        })
    }

    /// Config for tests: like testConfig() of the JS tests
    pub fn for_tests(data_dir: PathBuf) -> Config {
        let mut config = Config::load(|key| match key {
            "APP_BASE_URL" => Some("https://gamereleases.example.test".into()),
            "SMTP_HOST" => Some("smtp.example.test".into()),
            "SMTP_FROM" => Some("releases@example.test".into()),
            _ => None,
        })
        .unwrap();
        config.data_dir = data_dir;
        config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_follows_parse_pairs() {
        assert_eq!(parse_default_follows(" User001:USER002 , alice:bob ").unwrap(), vec![("user001".into(), "user002".into()), ("alice".into(), "bob".into())]);
        assert!(parse_default_follows("").unwrap().is_empty());
        assert!(parse_default_follows("user001").is_err());
        assert!(parse_default_follows("a:b:c").is_err());
    }

    #[test]
    fn locales_normalize() {
        assert_eq!(normalize_locale("de-DE").as_deref(), Some("de"));
        assert_eq!(normalize_locale("EN_us").as_deref(), Some("en"));
        assert_eq!(normalize_locale("fr"), None);
        assert_eq!(normalize_locale("dex"), None);
    }

    #[test]
    fn config_validates_smtp_security_and_origin() {
        let c = Config::load(|k| (k == "APP_BASE_URL").then(|| "https://Example.test:443/path?x".to_string())).unwrap();
        assert_eq!(c.base_url, "https://example.test");
        assert_eq!(c.port, 3000);
        assert_eq!(c.smtp.port, 587);
        assert!(Config::load(|k| (k == "SMTP_SECURITY").then(|| "tls".to_string())).is_err());
    }
}
