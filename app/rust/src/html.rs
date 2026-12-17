// html.js escaping plus the URL encoders and query handling used by the views and routes

/// Builds a String from fragments: cat!(a, b, c)
#[macro_export]
macro_rules! cat {
    ($($e:expr),* $(,)?) => {{
        let mut s = String::new();
        $( s.push_str(&$e); )*
        s
    }};
}

pub fn esc(s: &str) -> String {
    if !s.bytes().any(|c| matches!(c, b'&' | b'<' | b'>' | b'"' | b'\'')) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn when(cond: bool, s: &str) -> &str {
    if cond { s } else { "" }
}

pub fn if_else<'a>(cond: bool, a: &'a str, b: &'a str) -> &'a str {
    if cond { a } else { b }
}

pub fn join<T, F: FnMut(&T) -> String>(items: &[T], mut f: F) -> String {
    let mut out = String::new();
    for item in items {
        out.push_str(&f(item));
    }
    out
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn percent(out: &mut String, c: u8) {
    out.push('%');
    out.push(HEX[(c >> 4) as usize] as char);
    out.push(HEX[(c & 15) as usize] as char);
}

pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&c) {
            out.push(c as char);
        } else {
            percent(&mut out, c);
        }
    }
    out
}

/// application/x-www-form-urlencoded serializer of URLSearchParams
pub fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'*' | b'-' | b'.' | b'_') {
            out.push(c as char);
        } else if c == b' ' {
            out.push('+');
        } else {
            percent(&mut out, c);
        }
    }
    out
}

/// One key with its values, in insertion order
#[derive(Clone, Debug)]
pub struct Kv {
    pub key: String,
    pub vals: Vec<String>,
}

pub fn kv(key: &str, vals: &[&str]) -> Kv {
    Kv { key: key.to_string(), vals: vals.iter().map(|v| v.to_string()).collect() }
}

pub fn serialize_params(params: &[Kv]) -> String {
    let mut out = String::new();
    for p in params {
        for v in &p.vals {
            if !out.is_empty() {
                out.push('&');
            }
            out.push_str(&form_encode(&p.key));
            out.push('=');
            out.push_str(&form_encode(v));
        }
    }
    out
}

/// query() from views.js: empty values are skipped, "?…" or ""
pub fn query_string(params: &[Kv]) -> String {
    let filtered: Vec<Kv> = params
        .iter()
        .filter_map(|p| {
            let vals: Vec<String> = p.vals.iter().filter(|v| !v.is_empty()).cloned().collect();
            if vals.is_empty() { None } else { Some(Kv { key: p.key.clone(), vals }) }
        })
        .collect();
    let text = serialize_params(&filtered);
    if text.is_empty() { text } else { format!("?{text}") }
}

/// The parsed query object of server.js: repeated keys collect their values
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub entries: Vec<Kv>,
}

fn form_decode(s: &str) -> String {
    if !s.contains('+') && !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'+' {
            out.push(b' ');
        } else if c == b'%' && i + 2 < bytes.len() && bytes[i + 1].is_ascii_hexdigit() && bytes[i + 2].is_ascii_hexdigit() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
            out.push(u8::from_str_radix(hex, 16).unwrap());
            i += 2;
        } else {
            out.push(c);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Query {
    pub fn parse(text: &str) -> Query {
        let mut q = Query::default();
        for part in text.split('&') {
            if part.is_empty() {
                continue;
            }
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let (key, value) = (form_decode(key), form_decode(value));
            match q.entries.iter_mut().find(|e| e.key == key) {
                Some(e) => e.vals.push(value),
                None => q.entries.push(Kv { key, vals: vec![value] }),
            }
        }
        q
    }

    pub fn get(&self, key: &str) -> Option<&Vec<String>> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.vals)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The value when the key occurs exactly once (a string in the JS object)
    pub fn single(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(v) if v.len() == 1 => Some(&v[0]),
            _ => None,
        }
    }

    pub fn is(&self, key: &str, value: &str) -> bool {
        self.single(key) == Some(value)
    }

    pub fn joined(&self, key: &str) -> Option<String> {
        self.get(key).map(|v| v.join(","))
    }
}

/// Number.parseInt(text, 10); None for NaN
pub fn parse_int_js(s: &str) -> Option<i64> {
    let s = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c', '\u{a0}', '\u{feff}']);
    let (neg, s) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let digits: &str = &s[..s.bytes().take_while(|c| c.is_ascii_digit()).count()];
    if digits.is_empty() {
        return None;
    }
    let mut n: i64 = 0;
    for c in digits.bytes() {
        if n < 1_000_000_000_000_000 {
            n = n * 10 + (c - b'0') as i64;
        }
    }
    Some(if neg { -n } else { n })
}
