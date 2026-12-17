// auth.js: OpenID Connect authorization code flow with PKCE (Keycloak), following what
// openid-client/oauth4webapi do for the JS app: discovery with issuer check, client_secret_post,
// RFC 9207 `iss` check, ID token claim validation (iss, aud, azp, exp with 30 s tolerance, iat,
// sub, no nonce; like openid-client's defaults the signature of a token received directly from
// the token endpoint over TLS is not re-verified) and admin rights from the access token.

use base64::Engine;
use rand::RngExt;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use tokio::sync::Mutex;

use crate::clock::now_ms;
use crate::config::{Config, normalize_locale};
use crate::db::{Db, User};
use crate::html::encode_uri_component;

const CLOCK_TOLERANCE_S: f64 = 30.0;
const INTERACTION_ERRORS: [&str; 4] = ["login_required", "interaction_required", "consent_required", "account_selection_required"];

/// safeReturnPath(): only local paths
pub fn safe_return_path(value: Option<&str>) -> String {
    match value {
        Some(v) if v.starts_with('/') && !v.starts_with("//") && !v.contains('\\') => v.to_string(),
        _ => "/".to_string(),
    }
}

static UNSAFE_USERNAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9._-]+").unwrap());
static USERNAME_EDGES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-.]+|[-.]+$").unwrap());

fn claim_str<'a>(claims: &'a Value, key: &str) -> Option<&'a str> {
    claims.get(key).and_then(Value::as_str)
}

/// JS truthiness of a claim, as String(claim)
fn truthy_claim(claims: &Value, key: &str) -> Option<String> {
    match claims.get(key)? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        Value::Bool(true) => Some("true".into()),
        Value::Array(_) | Value::Object(_) => Some(claims[key].to_string()),
        _ => None,
    }
}

/// usernameFromClaims(): usernames end up in public calendar URLs, so keep them URL- and filename-safe
pub fn username_from_claims(claims: &Value) -> String {
    let from_email = claim_str(claims, "email").filter(|e| !e.is_empty()).map(|e| e.split('@').next().unwrap_or("").to_string()).filter(|s| !s.is_empty());
    let source = truthy_claim(claims, "preferred_username").or(from_email).or_else(|| truthy_claim(claims, "sub")).unwrap_or_default();
    let lower = source.to_lowercase();
    let cleaned = UNSAFE_USERNAME.replace_all(&lower, "-");
    let trimmed = USERNAME_EDGES.replace_all(&cleaned, "");
    let short: String = trimmed.chars().take(40).collect();
    if short.is_empty() { "user".into() } else { short }
}

fn b64url_decode(part: &str) -> Option<Vec<u8>> {
    // Buffer.from(x, 'base64url') ignores a dangling character
    let usable = if part.len() % 4 == 1 { &part[..part.len() - 1] } else { part };
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(usable.trim_end_matches('=')).ok()
}

static JWT_PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").unwrap());

/// adminUntilFromAccessToken(): the access token's expiry when it grants realm-management's
/// manage-realm role, else 0. Only for tokens from the server-side code exchange.
pub fn admin_until_from_access_token(access_token: &str, identity: &Value) -> Result<i64, String> {
    let malformed = || "The identity provider returned a malformed access token".to_string();
    let parts: Vec<&str> = access_token.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| !JWT_PART.is_match(p)) {
        return Err(malformed());
    }
    let payload = b64url_decode(parts[1]).ok_or_else(malformed)?;
    let claims: Value = serde_json::from_str(&String::from_utf8_lossy(&payload)).map_err(|_| malformed())?;
    let exp = claims.get("exp").and_then(|e| e.as_i64().or_else(|| e.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)));
    let mismatch = !claims.is_object()
        || claims.get("iss") != identity.get("iss")
        || claims.get("sub") != identity.get("sub")
        || exp.is_none_or(|exp| (exp as f64) <= now_ms() as f64 / 1000.0);
    if mismatch {
        return Err("The access token is expired or does not match the signed-in identity".into());
    }
    let roles = claims.pointer("/resource_access/realm-management/roles").and_then(Value::as_array);
    Ok(if roles.is_some_and(|r| r.iter().any(|role| role == "manage-realm")) { exp.unwrap() } else { 0 })
}

fn random_b64url(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill(&mut buf[..]);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

#[derive(Clone, Debug)]
struct Provider {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    iss_parameter_supported: bool,
    signing_algs: Option<Vec<String>>,
}

pub enum Completion {
    /// A silent attempt needs a regular login
    Interactive { return_to: String },
    Done { user: Box<User>, id_token: Option<String>, admin_until: i64, return_to: String },
}

pub struct Auth {
    config: Config,
    http: reqwest::Client,
    provider: Mutex<Option<Provider>>,
}

impl Auth {
    pub fn new(config: Config, http: reqwest::Client) -> Auth {
        Auth { config, http, provider: Mutex::new(None) }
    }

    pub fn configured(&self) -> bool {
        let o = &self.config.oidc;
        !o.issuer.is_empty() && !o.client_id.is_empty() && !o.client_secret.is_empty()
    }

    pub fn redirect_uri(&self) -> String {
        format!("{}/auth/callback", self.config.base_url)
    }

    /// Discovery is retried lazily so an SSO outage at startup does not disable login
    pub async fn provider(&self) -> Result<(), String> {
        self.load_provider().await.map(|_| ())
    }

    async fn load_provider(&self) -> Result<Provider, String> {
        let mut cached = self.provider.lock().await;
        if let Some(p) = cached.as_ref() {
            return Ok(p.clone());
        }
        let expected = url::Url::parse(&self.config.oidc.issuer).map_err(|e| format!("Invalid OAUTH_URL: {e}"))?;
        if expected.scheme() != "https" && expected.scheme() != "http" {
            return Err("only requests to HTTPS are allowed".into());
        }
        let mut discovery = expected.clone();
        let path = format!("{}/.well-known/openid-configuration", expected.path().trim_end_matches('/'));
        discovery.set_path(&path);
        let response = self.http.get(discovery.as_str()).header("Accept", "application/json").send().await.map_err(|e| format!("fetch failed: {e}"))?;
        if response.status().as_u16() != 200 {
            return Err("\"response\" is not a conform Authorization Server Metadata response (unexpected HTTP status code)".into());
        }
        let json: Value = response.json().await.map_err(|e| format!("failed to parse \"response\" body as JSON: {e}"))?;
        let issuer = json.get("issuer").and_then(Value::as_str).ok_or("\"response\" body \"issuer\" property must be a string")?;
        if url::Url::parse(issuer).map(|u| u.to_string()).ok().as_deref() != Some(expected.as_str()) {
            return Err("\"response\" body \"issuer\" property does not match the expected value".into());
        }
        let endpoint = |key: &str| json.get(key).and_then(Value::as_str).map(str::to_string);
        let provider = Provider {
            issuer: issuer.to_string(),
            authorization_endpoint: endpoint("authorization_endpoint").ok_or("authorization_endpoint missing")?,
            token_endpoint: endpoint("token_endpoint").ok_or("token_endpoint missing")?,
            iss_parameter_supported: json.get("authorization_response_iss_parameter_supported") == Some(&Value::Bool(true)),
            signing_algs: json.get("id_token_signing_alg_values_supported").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
        };
        *cached = Some(provider.clone());
        Ok(provider)
    }

    /// Keycloak's account console; its "back" link returns through /auth/refresh
    pub fn account_url(&self, return_to: &str) -> String {
        let base = format!("{}/account/", self.config.oidc.issuer.strip_suffix('/').unwrap_or(&self.config.oidc.issuer));
        let Ok(mut url) = url::Url::parse(&base) else { return base };
        let referrer_uri = format!("{}/auth/refresh?return={}", self.config.base_url, encode_uri_component(&safe_return_path(Some(return_to))));
        set_search_params(&mut url, &[("referrer", &self.config.oidc.client_id), ("referrer_uri", &referrer_uri)]);
        url.to_string()
    }

    /// The user's page in Keycloak's admin console
    pub fn admin_user_url(&self, sub: &str) -> Option<String> {
        static REALM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*)/realms/([^/]+)/?$").unwrap());
        let m = REALM.captures(&self.config.oidc.issuer)?;
        if sub.is_empty() {
            return None;
        }
        let realm = encode_uri_component(&m[2]);
        Some(format!("{}/admin/{realm}/console/#/{realm}/users/{}/settings", &m[1], encode_uri_component(sub)))
    }

    /// `silent` uses prompt=none, so profile changes sync without a login screen
    pub async fn login_url(&self, db: &Db, return_to: &str, silent: bool) -> Result<String, String> {
        let provider = self.load_provider().await?;
        let state = random_b64url(32);
        let verifier = random_b64url(32);
        db_store(db).save_login_state(&state, &verifier, &safe_return_path(Some(return_to)), silent);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = url::Url::parse(&provider.authorization_endpoint).map_err(|e| e.to_string())?;
        let redirect = self.redirect_uri();
        let mut params: Vec<(&str, &str)> = vec![
            ("redirect_uri", &redirect),
            ("scope", "openid profile email"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        if silent {
            params.push(("prompt", "none"));
        }
        params.push(("client_id", &self.config.oidc.client_id));
        params.push(("response_type", "code"));
        set_search_params(&mut url, &params);
        Ok(url.to_string())
    }

    /// The callback: `query` is the callback's query string, `path` its pathname
    pub async fn complete(&self, db: &Db, path: &str, query: &str) -> Result<Completion, String> {
        let params: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
        let get = |key: &str| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let state = get("state").filter(|s| !s.is_empty());
        let pending = state.as_deref().and_then(|s| db_store(db).take_login_state(s)).ok_or("Login expired or was started elsewhere; please try again")?;
        let return_to = if pending.return_to.is_empty() { "/".to_string() } else { pending.return_to.clone() };
        if let Some(error) = get("error").filter(|e| !e.is_empty()) {
            if pending.silent && INTERACTION_ERRORS.contains(&error.as_str()) {
                return Ok(Completion::Interactive { return_to });
            }
            return Err(get("error_description").filter(|d| !d.is_empty()).unwrap_or_else(|| format!("Login failed: {error}")));
        }
        let provider = self.load_provider().await?;
        // validateAuthResponse()
        match get("iss") {
            None if provider.iss_parameter_supported => return Err("response parameter \"iss\" (issuer) missing".into()),
            Some(iss) if iss != provider.issuer => return Err("unexpected \"iss\" (issuer) response parameter value".into()),
            _ => {}
        }
        let code = get("code").filter(|c| !c.is_empty()).ok_or("no authorization code in \"callbackParameters\"")?;
        // openid-client derives redirect_uri from the callback URL without its query
        let redirect_uri = url::Url::parse(&self.config.base_url).and_then(|b| b.join(path)).map(|u| u.to_string()).unwrap_or_else(|_| self.redirect_uri());
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("code", &code)
            .append_pair("code_verifier", &pending.verifier)
            .append_pair("grant_type", "authorization_code")
            .append_pair("client_id", &self.config.oidc.client_id)
            .append_pair("client_secret", &self.config.oidc.client_secret)
            .finish();
        let response = self
            .http
            .post(&provider.token_endpoint)
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded;charset=UTF-8")
            .body(body)
            .send()
            .await
            .map_err(|e| format!("fetch failed: {e}"))?;
        let status = response.status().as_u16();
        let json: Value = response.json().await.unwrap_or(Value::Null);
        if status != 200 {
            if json.get("error").is_some() {
                return Err("server responded with an error in the response body".into());
            }
            return Err("\"response\" is not a conform Token Endpoint response (unexpected HTTP status code)".into());
        }
        let access_token = json.get("access_token").and_then(Value::as_str).ok_or("\"response\" body \"access_token\" property must be a string")?;
        json.get("token_type").and_then(Value::as_str).ok_or("\"response\" body \"token_type\" property must be a string")?;
        let id_token = json.get("id_token").and_then(Value::as_str).ok_or("\"response\" body \"id_token\" property must be a string")?;
        let claims = self.validate_id_token(&provider, id_token)?;
        let admin_until = admin_until_from_access_token(access_token, &claims)?;
        let store = db_store(db);
        let email = claim_str(&claims, "email");
        let locale = claim_str(&claims, "locale").and_then(normalize_locale);
        let sub = claim_str(&claims, "sub").unwrap_or_default();
        // Only usernames are shown anywhere, so full names are not kept
        let user = store.upsert_user(sub, &username_from_claims(&claims), email, None, locale.as_deref());
        if !self.config.default_follows.is_empty() {
            store.apply_default_follows(&self.config.default_follows);
        }
        Ok(Completion::Done { user: Box::new(user), id_token: Some(id_token.to_string()), admin_until, return_to })
    }

    fn validate_id_token(&self, provider: &Provider, token: &str) -> Result<Value, String> {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 {
            return Err("Invalid JWT".into());
        }
        let header: Value = b64url_decode(parts[0])
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(Value::is_object)
            .ok_or("failed to parse JWT Header body as base64url encoded JSON")?;
        let alg = header.get("alg").and_then(Value::as_str).unwrap_or("");
        let allowed = match &provider.signing_algs {
            Some(algs) => algs.iter().any(|a| a == alg),
            None => alg == "RS256",
        };
        if !allowed || alg == "none" {
            return Err("unexpected JWT \"alg\" header parameter".into());
        }
        if header.get("crit").is_some() {
            return Err("no JWT \"crit\" header parameter extensions are supported".into());
        }
        let claims: Value = b64url_decode(parts[1])
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(Value::is_object)
            .ok_or("failed to parse JWT Payload body as base64url encoded JSON")?;
        let now = (now_ms() / 1000) as f64;
        for required in ["aud", "exp", "iat", "iss", "sub"] {
            if claims.get(required).is_none() {
                return Err(format!("JWT \"{required}\" claim missing"));
            }
        }
        let exp = claims["exp"].as_f64().ok_or("unexpected JWT \"exp\" (expiration time) claim type")?;
        if exp <= now - CLOCK_TOLERANCE_S {
            return Err("unexpected JWT \"exp\" (expiration time) claim value, expiration is past current timestamp".into());
        }
        claims["iat"].as_f64().ok_or("unexpected JWT \"iat\" (issued at) claim type")?;
        if let Some(nbf) = claims.get("nbf") {
            let nbf = nbf.as_f64().ok_or("unexpected JWT \"nbf\" (not before) claim type")?;
            if nbf > now + CLOCK_TOLERANCE_S {
                return Err("unexpected JWT \"nbf\" (not before) claim value".into());
            }
        }
        if claims["iss"].as_str() != Some(provider.issuer.as_str()) {
            return Err("unexpected JWT \"iss\" (issuer) claim value".into());
        }
        let client_id = &self.config.oidc.client_id;
        let audience_ok = match &claims["aud"] {
            Value::String(a) => a == client_id,
            Value::Array(list) => list.iter().any(|a| a.as_str() == Some(client_id)),
            _ => false,
        };
        if !audience_ok {
            return Err("unexpected JWT \"aud\" (audience) claim value".into());
        }
        if !claims["sub"].is_string() {
            return Err("unexpected JWT \"sub\" (subject) claim type".into());
        }
        if claims.get("nonce").is_some() {
            return Err("unexpected ID Token \"nonce\" claim value".into());
        }
        if let Value::Array(list) = &claims["aud"]
            && list.len() != 1
        {
            match claims.get("azp").and_then(Value::as_str) {
                None => return Err("ID Token \"aud\" (audience) claim includes additional untrusted audiences".into()),
                Some(azp) if azp != client_id => return Err("unexpected ID Token \"azp\" (authorized party) claim value".into()),
                _ => {}
            }
        }
        Ok(claims)
    }
}

/// url.searchParams.set(...) for each pair: replaces existing keys, appends new ones (form-encoded)
fn set_search_params(url: &mut url::Url, pairs: &[(&str, &str)]) {
    let mut existing: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    for (key, value) in pairs {
        if let Some(index) = existing.iter().position(|(k, _)| k == key) {
            existing[index].1 = value.to_string();
            let mut i = index + 1;
            while i < existing.len() {
                if existing[i].0 == *key {
                    existing.remove(i);
                } else {
                    i += 1;
                }
            }
        } else {
            existing.push((key.to_string(), value.to_string()));
        }
    }
    let query = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(existing).finish();
    url.set_query(if query.is_empty() { None } else { Some(&query) });
}

fn db_store(db: &Db) -> crate::db::PooledStore {
    // `Db::get` needs the Arc; the pool is always used through one
    db.get_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn jwt(claims: &Value) -> String {
        let e = |v: &Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
        format!("{}.{}.signature", e(&json!({ "alg": "RS256" })), e(claims))
    }

    #[test]
    fn auth_helpers_keep_redirects_local_and_usernames_url_safe() {
        assert_eq!(safe_return_path(Some("/u/alice?x=1")), "/u/alice?x=1");
        assert_eq!(safe_return_path(Some("//evil.test")), "/");
        assert_eq!(safe_return_path(Some("/\\evil.test")), "/");
        assert_eq!(safe_return_path(Some("https://evil.test")), "/");
        assert_eq!(safe_return_path(None), "/");
        assert_eq!(username_from_claims(&json!({ "preferred_username": "Alice Example" })), "alice-example");
        assert_eq!(username_from_claims(&json!({ "email": "Bob.Smith@example.test" })), "bob.smith");
        assert_eq!(username_from_claims(&json!({ "sub": "--weird..name--" })), "weird..name");
        assert_eq!(username_from_claims(&json!({ "preferred_username": "...", "sub": "x" })), "user");
        assert_eq!(username_from_claims(&json!({ "preferred_username": "a".repeat(60) })).len(), 40);
    }

    #[test]
    fn only_the_access_token_client_role_produces_an_admin_grant_bounded_by_its_expiry() {
        let now = now_ms() / 1000;
        let identity = json!({ "iss": "https://sso.example.test/realms/test", "sub": "user-1" });
        let admin = json!({ "iss": identity["iss"], "sub": "user-1", "exp": now + 60, "resource_access": { "realm-management": { "roles": ["manage-realm"] } } });
        assert_eq!(admin_until_from_access_token(&jwt(&admin), &identity), Ok(now + 60));
        let plain = json!({ "iss": identity["iss"], "sub": "user-1", "exp": now + 60, "realm_access": { "roles": ["manage-realm"] } });
        assert_eq!(admin_until_from_access_token(&jwt(&plain), &identity), Ok(0));
        let other = json!({ "iss": identity["iss"], "sub": "user-2", "exp": now + 60 });
        assert!(admin_until_from_access_token(&jwt(&other), &identity).is_err());
        let expired = json!({ "iss": identity["iss"], "sub": "user-1", "exp": now - 1 });
        assert!(admin_until_from_access_token(&jwt(&expired), &identity).is_err());
        assert!(admin_until_from_access_token("not-a-jwt", &identity).is_err());
        assert!(admin_until_from_access_token("a.b+c.d", &identity).is_err());
    }
}
