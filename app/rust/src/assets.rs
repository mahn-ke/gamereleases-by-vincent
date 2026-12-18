// The browser files of app/public and the mail icons (rust/assets/mail), compiled into the binary;
// app/public is served under /static like the former express.static(PUBLIC_DIR, { maxAge: '1h' })

use sha2::{Digest, Sha256};

pub struct Asset {
    pub name: &'static str,
    pub content_type: &'static str,
    pub bytes: &'static [u8],
}

pub const PUBLIC: [Asset; 4] = [
    Asset { name: "app.css", content_type: "text/css; charset=utf-8", bytes: include_bytes!("../../public/app.css") },
    Asset { name: "app.js", content_type: "text/javascript; charset=utf-8", bytes: include_bytes!("../../public/app.js") },
    Asset { name: "icon.svg", content_type: "image/svg+xml", bytes: include_bytes!("../../public/icon.svg") },
    Asset { name: "icon-64.png", content_type: "image/png", bytes: include_bytes!("../../public/icon-64.png") },
];

pub const MAIL_LOGO: &[u8] = include_bytes!("../../public/icon-64.png");
pub const MAIL_PLATFORMS: &[u8] = include_bytes!("../assets/mail/platforms.png");
pub const MAIL_NO_COVER: &[u8] = include_bytes!("../assets/mail/no-cover.png");

pub fn public(name: &str) -> Option<&'static Asset> {
    PUBLIC.iter().find(|a| a.name == name)
}

/// The first 10 hex digits of the file's SHA-256 (content-hashed URLs in the layout)
pub fn version(name: &str) -> String {
    let hex: String = Sha256::digest(public(name).unwrap().bytes).iter().map(|b| format!("{b:02x}")).collect();
    hex[..10].to_string()
}
