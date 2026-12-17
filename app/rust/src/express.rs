// The parts of Express 5 behaviour that clients can observe: route matching (case-insensitive,
// optional trailing slash, decoded params), body parsing limits, res.send() with weak ETags and
// 304s, res.redirect() content negotiation, res.cookie() serialisation and HEAD handling.

use base64::Engine;
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::html::Query;

#[derive(Clone, Debug, Default)]
pub struct Req {
    /// Upper-case method as sent
    pub method: String,
    /// The request target as received (req.originalUrl)
    pub original_url: String,
    /// The raw (still percent-encoded) pathname (req.path)
    pub path: String,
    pub query: Query,
    pub headers: Vec<(String, String)>,
    /// req.body: Null when no parser ran, else the parsed JSON or form object
    pub body: Value,
}

impl Req {
    /// req.get(name): the first header with that name (Node joins repeated cookie headers with "; ")
    pub fn header(&self, name: &str) -> Option<String> {
        let mut values = self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
        let first = values.next()?;
        if name.eq_ignore_ascii_case("cookie") {
            let rest: Vec<&str> = values.collect();
            if !rest.is_empty() {
                return Some(std::iter::once(first).chain(rest).collect::<Vec<_>>().join("; "));
            }
        }
        Some(first.to_string())
    }

    pub fn is_head(&self) -> bool {
        self.method == "HEAD"
    }

    /// GET routes also answer HEAD
    pub fn is_get(&self) -> bool {
        self.method == "GET" || self.method == "HEAD"
    }

    /// req.body?.[key]
    pub fn body_field(&self, key: &str) -> Option<&Value> {
        self.body.as_object().and_then(|o| o.get(key))
    }

    /// req.body?.[key] when it is a string
    pub fn body_str(&self, key: &str) -> Option<&str> {
        self.body_field(key).and_then(Value::as_str)
    }
}

/// decodeURIComponent; None where JS throws a URIError
pub fn decode_uri_component(s: &str) -> Option<String> {
    if !s.contains('%') {
        return Some(s.to_string());
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let value = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
            out.push(value);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// decodeURIComponent threw a URIError ("URI malformed")
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UriMalformed;

/// parseCookies() of server.js: last occurrence wins; Err where decodeURIComponent throws
pub fn parse_cookies(header: &str) -> Result<Vec<(String, String)>, UriMalformed> {
    let mut cookies: Vec<(String, String)> = Vec::new();
    for part in header.split(';') {
        let Some(index) = part.find('=') else { continue };
        if index == 0 {
            continue;
        }
        let key = part[..index].trim().to_string();
        let value = decode_uri_component(part[index + 1..].trim()).ok_or(UriMalformed)?;
        match cookies.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => cookies.push((key, value)),
        }
    }
    Ok(cookies)
}

pub fn cookie<'a>(cookies: &'a [(String, String)], name: &str) -> Option<&'a str> {
    cookies.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// Matches an Express route pattern (`/u/:username`, `/:username/:token.ics`) against a raw path:
/// case-insensitive literals, one optional trailing slash, params `[^/]+?` decoded with
/// decodeURIComponent. Ok(None): no match; Err(value): a param that cannot be decoded (400).
pub fn match_route(pattern: &str, path: &str) -> Result<Option<Vec<String>>, String> {
    let path = if path.len() > 1 { path.strip_suffix('/').unwrap_or(path) } else { path };
    let pattern_segments: Vec<&str> = pattern.split('/').collect();
    let path_segments: Vec<&str> = path.split('/').collect();
    if pattern_segments.len() != path_segments.len() {
        return Ok(None);
    }
    let mut params = Vec::new();
    for (p, s) in pattern_segments.iter().zip(&path_segments) {
        if let Some(name) = p.strip_prefix(':') {
            // A param, optionally followed by a literal suffix (":token.ics", ":id.jpg")
            let suffix = name.find('.').map(|i| &name[i..]).unwrap_or("");
            if s.len() <= suffix.len() || !s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
                return Ok(None);
            }
            let raw = &s[..s.len() - suffix.len()];
            if raw.is_empty() {
                return Ok(None);
            }
            params.push(decode_uri_component(raw).ok_or_else(|| raw.to_string())?);
        } else if !p.eq_ignore_ascii_case(s) {
            return Ok(None);
        }
    }
    Ok(Some(params))
}

/// app.use(prefix): matches the prefix on a segment boundary, case-insensitively
pub fn under(prefix: &str, path: &str) -> bool {
    path.len() >= prefix.len()
        && path[..prefix.len()].eq_ignore_ascii_case(prefix)
        && (path.len() == prefix.len() || path.as_bytes()[prefix.len()] == b'/')
}

/// encodeurl(): percent-encodes what may not appear in a URL, keeping existing escapes
pub fn encode_url(url: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = url.as_bytes();
    let mut out = String::with_capacity(url.len());
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let allowed = matches!(c, 0x21 | 0x23..=0x3B | 0x3D | 0x3F..=0x5F | 0x61..=0x7A | 0x7C | 0x7E);
        if c == b'%' {
            let valid = bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit);
            if valid {
                out.push('%');
            } else {
                out.push_str("%25");
            }
        } else if allowed {
            out.push(c as char);
        } else {
            out.push('%');
            out.push(HEX[(c >> 4) as usize] as char);
            out.push(HEX[(c & 15) as usize] as char);
        }
        i += 1;
    }
    out
}

/// Express's default weak ETag: W/"<length hex>-<base64 sha1, 27 chars>"
pub fn weak_etag(body: &[u8]) -> String {
    if body.is_empty() {
        return "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"".to_string();
    }
    let hash = base64::engine::general_purpose::STANDARD.encode(Sha1::digest(body));
    format!("W/\"{:x}-{}\"", body.len(), &hash[..27])
}

/// fresh(): If-None-Match / If-Modified-Since against the response validators
fn is_fresh(req: &Req, etag: Option<&str>, last_modified: Option<&str>) -> bool {
    let none_match = req.header("if-none-match");
    let modified_since = req.header("if-modified-since");
    if none_match.is_none() && modified_since.is_none() {
        return false;
    }
    if let Some(cc) = req.header("cache-control")
        && cc.split(',').any(|d| d.trim().eq_ignore_ascii_case("no-cache"))
    {
        return false;
    }
    if let Some(none_match) = none_match.filter(|v| v != "*") {
        let Some(etag) = etag else { return false };
        let strip = |t: &str| t.trim().trim_start_matches("W/").to_string();
        if !none_match.split(',').any(|t| strip(t) == strip(etag)) {
            return false;
        }
    }
    if let Some(since) = modified_since {
        let Some(last) = last_modified else { return false };
        let parse = |v: &str| chrono::DateTime::parse_from_rfc2822(v.trim()).ok().map(|t| t.timestamp());
        match (parse(last), parse(&since)) {
            (Some(l), Some(s)) if l <= s => {}
            _ => return false,
        }
    }
    true
}

/// res.format({ text, html, default }): which of text/plain, text/html the Accept header prefers
/// (negotiator: q, then specificity, then Accept order, then this order); None when neither
pub fn negotiate_text_or_html(accept: Option<&str>) -> Option<&'static str> {
    let Some(accept) = accept else { return Some("text") };
    let mut ranges: Vec<(String, String, f64, usize)> = Vec::new();
    for (index, part) in accept.split(',').enumerate() {
        let mut pieces = part.split(';');
        let media = pieces.next().unwrap_or("").trim().to_ascii_lowercase();
        let Some((ty, sub)) = media.split_once('/') else { continue };
        let mut q = 1.0;
        for p in pieces {
            if let Some((k, v)) = p.split_once('=')
                && k.trim().eq_ignore_ascii_case("q")
            {
                q = v.trim().parse().unwrap_or(1.0);
            }
        }
        ranges.push((ty.trim().to_string(), sub.trim().to_string(), q, index));
    }
    let priority = |ty: &str, sub: &str| {
        let mut best: Option<(f64, u8, usize)> = None;
        for (rt, rs, q, o) in &ranges {
            let mut s = 0;
            if rt == ty {
                s |= 4;
            } else if rt != "*" {
                continue;
            }
            if rs == sub {
                s |= 2;
            } else if rs != "*" {
                continue;
            }
            // negotiator keeps the most specific range, then the highest q, then the latest one
            let better = match best {
                None => true,
                Some((bq, bs, bo)) => s > bs || (s == bs && (*q > bq || (*q == bq && *o > bo))),
            };
            if better {
                best = Some((*q, s, *o));
            }
        }
        best
    };
    let mut candidates: Vec<(&'static str, f64, u8, usize, usize)> = Vec::new();
    for (i, (name, ty, sub)) in [("text", "text", "plain"), ("html", "text", "html")].iter().enumerate() {
        if let Some((q, s, o)) = priority(ty, sub)
            && q > 0.0
        {
            candidates.push((name, q, s, o, i));
        }
    }
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(b.2.cmp(&a.2)).then(a.3.cmp(&b.3)).then(a.4.cmp(&b.4)));
    candidates.first().map(|c| c.0)
}

fn status_message(status: u16) -> &'static str {
    match status {
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        _ => "Found",
    }
}

fn escape_html(s: &str) -> String {
    crate::html::esc(s)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// res.send(): Content-Type default, ETag, freshness
    Send,
    /// res.end() / redirects: body as is
    End,
}

#[derive(Debug)]
pub struct Res {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    kind: Kind,
}

impl Default for Res {
    fn default() -> Self {
        Res { status: 200, headers: Vec::new(), body: Vec::new(), kind: Kind::Send }
    }
}

impl Res {
    pub fn new() -> Res {
        Res::default()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// res.set(): replaces a header
    pub fn set(&mut self, name: &str, value: &str) -> &mut Self {
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn append(&mut self, name: &str, value: &str) -> &mut Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn remove(&mut self, name: &str) {
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
    }

    pub fn status(&mut self, status: u16) -> &mut Self {
        self.status = status;
        self
    }

    /// res.send(html string)
    pub fn send_html(&mut self, body: String) -> &mut Self {
        if self.get("content-type").is_none() {
            self.set("Content-Type", "text/html; charset=utf-8");
        }
        self.body = body.into_bytes();
        self.kind = Kind::Send;
        self
    }

    /// res.type('text').send(string)
    pub fn send_text(&mut self, body: &str) -> &mut Self {
        self.set("Content-Type", "text/plain; charset=utf-8");
        self.body = body.as_bytes().to_vec();
        self.kind = Kind::Send;
        self
    }

    /// res.send(string) after a Content-Type was set (charset added)
    pub fn send_typed(&mut self, content_type: &str, body: String) -> &mut Self {
        self.set("Content-Type", content_type);
        self.body = body.into_bytes();
        self.kind = Kind::Send;
        self
    }

    /// res.send(Buffer)
    pub fn send_bytes(&mut self, content_type: &str, body: Vec<u8>) -> &mut Self {
        self.set("Content-Type", content_type);
        self.body = body;
        self.kind = Kind::Send;
        self
    }

    /// res.json(value)
    pub fn json(&mut self, value: &Value) -> &mut Self {
        self.set("Content-Type", "application/json; charset=utf-8");
        self.body = value.to_string().into_bytes();
        self.kind = Kind::Send;
        self
    }

    /// res.status(n).end()
    pub fn end(&mut self, status: u16) -> &mut Self {
        self.status = status;
        self.body.clear();
        self.kind = Kind::End;
        self
    }

    /// res.redirect(status, url) with Express's content negotiation
    pub fn redirect(&mut self, req: &Req, status: u16, url: &str) -> &mut Self {
        let address = encode_url(url);
        self.set("Location", &address);
        self.append("Vary", "Accept");
        let message = status_message(status);
        let body = match negotiate_text_or_html(req.header("accept").as_deref()) {
            Some("text") => {
                self.set("Content-Type", "text/plain; charset=utf-8");
                format!("{message}. Redirecting to {address}")
            }
            Some(_) => {
                self.set("Content-Type", "text/html; charset=utf-8");
                format!("<!DOCTYPE html><head><title>{message}</title></head><body><p>{message}. Redirecting to {}</p></body>", escape_html(&address))
            }
            None => String::new(),
        };
        self.status = status;
        self.body = body.into_bytes();
        self.kind = Kind::End;
        self
    }

    /// res.end(body) with a status, for responses built outside res.send()
    pub fn redirect_raw(&mut self, status: u16, body: String) -> &mut Self {
        self.status = status;
        self.body = body.into_bytes();
        self.kind = Kind::End;
        self
    }

    /// res.cookie(name, value, { httpOnly, secure, sameSite: 'lax', path: '/', maxAge })
    pub fn cookie(&mut self, name: &str, value: &str, max_age_seconds: i64, secure: bool) -> &mut Self {
        let expires = chrono::DateTime::from_timestamp_millis(crate::clock::now_ms() + max_age_seconds * 1000).unwrap();
        let mut c = format!(
            "{name}={}; Max-Age={max_age_seconds}; Path=/; Expires={}; HttpOnly",
            crate::html::encode_uri_component(value),
            expires.format("%a, %d %b %Y %H:%M:%S GMT")
        );
        if secure {
            c.push_str("; Secure");
        }
        c.push_str("; SameSite=Lax");
        self.append("Set-Cookie", &c)
    }

    /// res.clearCookie(name, { path: '/' })
    pub fn clear_cookie(&mut self, name: &str) -> &mut Self {
        self.append("Set-Cookie", &format!("{name}=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT"))
    }

    /// What Express/Node add on the way out: Content-Length, the weak ETag and 304 for
    /// res.send(), and no body for HEAD
    pub fn finish(mut self, req: &Req) -> Res {
        if self.kind == Kind::Send {
            if self.get("etag").is_none() {
                let etag = weak_etag(&self.body);
                self.set("ETag", &etag);
            }
            let fresh = req.is_get()
                && ((200..300).contains(&self.status) || self.status == 304)
                && is_fresh(req, self.get("etag"), self.get("last-modified"));
            if fresh {
                self.status = 304;
            }
            if self.status == 204 || self.status == 304 {
                self.remove("Content-Type");
                self.remove("Content-Length");
                self.body.clear();
            } else {
                let len = self.body.len().to_string();
                self.set("Content-Length", &len);
            }
        } else {
            let len = self.body.len().to_string();
            self.set("Content-Length", &len);
        }
        if req.is_head() {
            self.body.clear();
        }
        self
    }
}

/// Errors of the JSON/urlencoded body parsers (status, message)
#[derive(Debug, PartialEq)]
pub struct BodyError {
    pub status: u16,
    pub message: String,
}

fn media_type(content_type: &str) -> String {
    content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

/// express.json({ limit: '4kb' }) and express.urlencoded({ extended: false, limit: '128kb', parameterLimit: 4000 })
pub fn parse_body(content_type: Option<&str>, body: &[u8]) -> Result<Value, BodyError> {
    let Some(content_type) = content_type else { return Ok(Value::Null) };
    let media = media_type(content_type);
    let is_json = media == "application/json" || (media.starts_with("application/") && media.ends_with("+json"));
    if is_json {
        if body.len() > 4 * 1024 {
            return Err(BodyError { status: 413, message: "request entity too large".into() });
        }
        let text = String::from_utf8_lossy(body);
        if text.trim().is_empty() {
            return Ok(Value::Object(Default::default()));
        }
        // strict mode: only objects and arrays (body-parser re-parses the text up to the first
        // character with '#' in its place to get V8's message)
        let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r']);
        let first = trimmed.chars().next().unwrap_or(' ');
        if first != '{' && first != '[' {
            let partial = format!("{}#", &text[..text.len() - trimmed.len()]);
            return Err(BodyError { status: 400, message: format!("Unexpected token '{first}', \"{partial}\" is not valid JSON") });
        }
        // V8's messages for the common case; other syntax errors get a message of their own
        return serde_json::from_str::<Value>(&text).map_err(|e| BodyError {
            status: 400,
            message: if e.classify() == serde_json::error::Category::Eof { "Unexpected end of JSON input".into() } else { format!("Invalid JSON at line {} column {}", e.line(), e.column()) },
        });
    }
    if media == "application/x-www-form-urlencoded" {
        if body.len() > 128 * 1024 {
            return Err(BodyError { status: 413, message: "request entity too large".into() });
        }
        let text = String::from_utf8_lossy(body);
        if text.split('&').filter(|p| !p.is_empty()).count() > 4000 {
            return Err(BodyError { status: 413, message: "too many parameters".into() });
        }
        let query = Query::parse(&text);
        let mut object = serde_json::Map::new();
        for entry in query.entries {
            let value = if entry.vals.len() == 1 { Value::String(entry.vals[0].clone()) } else { Value::Array(entry.vals.into_iter().map(Value::String).collect()) };
            object.insert(entry.key, value);
        }
        return Ok(Value::Object(object));
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_match_like_express() {
        assert_eq!(match_route("/u/:username", "/u/alice").unwrap(), Some(vec!["alice".to_string()]));
        assert_eq!(match_route("/u/:username", "/U/alice/").unwrap(), Some(vec!["alice".to_string()]));
        assert_eq!(match_route("/u/:username", "/u/al%20ice").unwrap(), Some(vec!["al ice".to_string()]));
        assert_eq!(match_route("/u/:username", "/u/a/b").unwrap(), None);
        assert_eq!(match_route("/:username/:token.ics", "/alice/abc.def.ICS").unwrap(), Some(vec!["alice".into(), "abc.def".into()]));
        assert_eq!(match_route("/:username/:token.ics", "/alice/.ics").unwrap(), None);
        assert_eq!(match_route("/u/:username", "/u/%E0%A4%A").unwrap_err(), "%E0%A4%A");
        assert!(under("/api/admin", "/API/admin/status"));
        assert!(!under("/api/admin", "/api/administer"));
    }

    #[test]
    fn etags_and_urls() {
        assert_eq!(weak_etag(b""), "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"");
        assert_eq!(weak_etag(b"hello"), "W/\"5-qvTGHdzF6KLavt4PO0gs2a6pQ00\"");
        assert_eq!(encode_url("/u/a b?x=%41%zz"), "/u/a%20b?x=%41%25zz");
        assert_eq!(encode_url("/ü"), "/%C3%BC");
    }

    #[test]
    fn redirects_negotiate_text_first() {
        assert_eq!(negotiate_text_or_html(None), Some("text"));
        assert_eq!(negotiate_text_or_html(Some("*/*")), Some("text"));
        assert_eq!(negotiate_text_or_html(Some("text/html,application/xhtml+xml,*/*;q=0.8")), Some("html"));
        assert_eq!(negotiate_text_or_html(Some("application/json")), None);
    }

    #[test]
    fn cookies_parse_like_server_js() {
        assert_eq!(parse_cookies("a=1; gr_session=x%20y; a=2").unwrap(), vec![("a".into(), "2".into()), ("gr_session".into(), "x y".into())]);
        assert!(parse_cookies("gr_session=%E0%A4%A").is_err());
    }

    #[test]
    fn bodies_parse_like_body_parser() {
        let form = parse_body(Some("application/x-www-form-urlencoded"), b"platform=PC&platform=Switch+2&all=1").unwrap();
        assert_eq!(form["platform"], serde_json::json!(["PC", "Switch 2"]));
        assert_eq!(form["all"], "1");
        assert_eq!(parse_body(Some("application/json"), &[b' '; 5000]).unwrap_err().status, 413);
        assert_eq!(parse_body(Some("application/json"), b"nope").unwrap_err().status, 400);
        assert_eq!(parse_body(None, b"x").unwrap(), Value::Null);
    }
}
