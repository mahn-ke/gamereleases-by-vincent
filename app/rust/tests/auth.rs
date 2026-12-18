// test/auth.test.js: the OIDC flow against a fake provider (discovery + token endpoint)

mod common;

use base64::Engine;
use common::*;
use gamereleases::auth::{Auth, Completion};
use gamereleases::config::Config;
use gamereleases::db::Db;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn param(url: &str, key: &str) -> Option<String> {
    url::Url::parse(url).unwrap().query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
}

fn jwt(claims: &Value) -> String {
    let e = |v: &Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
    format!("{}.{}.signature", e(&json!({ "alg": "RS256" })), e(claims))
}

struct Setup {
    auth: Auth,
    db: Arc<Db>,
    issuer: String,
    _dir: tempfile::TempDir,
    /// The token endpoint's next answer
    tokens: Arc<Mutex<Value>>,
}

/// Offline provider metadata like the JS test (served by a local fake instead of Keycloak)
async fn setup() -> Setup {
    let tokens: Arc<Mutex<Value>> = Arc::new(Mutex::new(Value::Null));
    let issuer: Arc<Mutex<String>> = Arc::default();
    let (reply, iss) = (tokens.clone(), issuer.clone());
    let base = serve(handler(move |path, _| {
        let issuer = iss.lock().unwrap().clone();
        if path.ends_with("/.well-known/openid-configuration") {
            let doc = json!({ "issuer": issuer, "authorization_endpoint": format!("{issuer}/protocol/openid-connect/auth"), "token_endpoint": format!("{issuer}/protocol/openid-connect/token") });
            return (200, doc.to_string());
        }
        (200, reply.lock().unwrap().to_string())
    }))
    .await;
    let realm = format!("{base}/realms/test");
    *issuer.lock().unwrap() = realm.clone();
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::for_tests(dir.path().to_path_buf());
    config.oidc.issuer = realm.clone();
    config.oidc.client_id = "gamereleases-abc".into();
    config.oidc.client_secret = "x".into();
    let db = Db::open(dir.path()).unwrap();
    Setup { auth: Auth::new(config, gamereleases::http_client()), db, issuer: realm, _dir: dir, tokens }
}

#[tokio::test]
async fn silent_login_asks_the_provider_for_prompt_none_and_remembers_it() {
    let s = setup().await;
    let regular = s.auth.login_url(&s.db, "/reminders", false).await.unwrap();
    assert_eq!(param(&regular, "prompt"), None);
    let silent = s.auth.login_url(&s.db, "/reminders", true).await.unwrap();
    assert_eq!(param(&silent, "prompt").as_deref(), Some("none"));
    assert_eq!(param(&silent, "redirect_uri").as_deref(), Some("https://gamereleases.example.test/auth/callback"));
    assert!(s.db.get().take_login_state(&param(&silent, "state").unwrap()).unwrap().silent);
}

#[tokio::test]
async fn a_silent_attempt_needing_interaction_falls_back_other_errors_fail() {
    let s = setup().await;
    let state = |url: String| param(&url, "state").unwrap();
    let silent = state(s.auth.login_url(&s.db, "/reminders", true).await.unwrap());
    match s.auth.complete(&s.db, "/auth/callback", &format!("error=login_required&state={silent}")).await {
        Ok(Completion::Interactive { return_to }) => assert_eq!(return_to, "/reminders"),
        _ => panic!("expected the interactive fallback"),
    }
    let regular = state(s.auth.login_url(&s.db, "/", false).await.unwrap());
    let error = s.auth.complete(&s.db, "/auth/callback", &format!("error=login_required&state={regular}")).await.err().unwrap();
    assert!(error.contains("login_required"), "{error}");
    let denied = state(s.auth.login_url(&s.db, "/", true).await.unwrap());
    let error = s.auth.complete(&s.db, "/auth/callback", &format!("error=access_denied&error_description=Nope&state={denied}")).await.err().unwrap();
    assert!(error.contains("Nope"), "{error}");
}

#[tokio::test]
async fn account_console_link_returns_through_a_silent_refresh() {
    let s = setup().await;
    let url = url::Url::parse(&s.auth.account_url("/reminders")).unwrap();
    assert_eq!(format!("{}{}", url.origin().ascii_serialization(), url.path()), format!("{}/account/", s.issuer));
    assert_eq!(param(url.as_str(), "referrer").as_deref(), Some("gamereleases-abc"));
    assert_eq!(param(url.as_str(), "referrer_uri").as_deref(), Some("https://gamereleases.example.test/auth/refresh?return=%2Freminders"));
}

#[tokio::test]
async fn code_exchange_reads_admin_roles_and_expiry_from_the_access_token_not_the_id_token() {
    let s = setup().await;
    let now = gamereleases::clock::now_s();
    let mut identity = json!({ "iss": s.issuer, "sub": "user-1", "aud": "gamereleases-abc", "iat": now, "exp": now + 3600, "preferred_username": "admin" });
    let mut access = json!({ "iss": s.issuer, "sub": "user-1", "exp": now + 60, "resource_access": { "realm-management": { "roles": ["manage-realm"] } } });
    let complete = |identity: &Value, access: &Value| {
        *s.tokens.lock().unwrap() = json!({ "access_token": jwt(access), "id_token": jwt(identity), "token_type": "Bearer", "expires_in": 60 });
        async {
            let state = param(&s.auth.login_url(&s.db, "/reminders", false).await.unwrap(), "state").unwrap();
            match s.auth.complete(&s.db, "/auth/callback", &format!("code=test-code&state={state}")).await {
                Ok(Completion::Done { admin_until, user, .. }) => (admin_until, user.username),
                Ok(_) => panic!("unexpected interactive fallback"),
                Err(error) => panic!("login failed: {error}"),
            }
        }
    };
    assert_eq!(complete(&identity, &access).await, (now + 60, "admin".to_string()));
    identity["resource_access"] = access["resource_access"].clone();
    access["resource_access"] = json!({});
    assert_eq!(complete(&identity, &access).await.0, 0);
}
