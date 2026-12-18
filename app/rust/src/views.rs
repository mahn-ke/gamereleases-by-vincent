// views.js: server-rendered pages, byte-identical to the original templates

use chrono::Datelike;
use regex::Regex;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use crate::cat;
use crate::db::{Event, Game, Person, PersonRow, Profile, User};
use serde_json::Value;
use crate::events::{by_hotness, event_state};
use crate::html::*;
use crate::i18n::{A, Translator};
use crate::timeutil::*;

pub const ICON_BELL: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 22a2.5 2.5 0 0 0 2.45-2h-4.9A2.5 2.5 0 0 0 12 22Zm7-6V11a7 7 0 0 0-5.5-6.84V3.5a1.5 1.5 0 0 0-3 0v.66A7 7 0 0 0 5 11v5l-2 2v1h18v-1Z"/></svg>"#;
pub const ICON_PLAY: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg>"#;
pub const ICON_PAD: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 6h10a5 5 0 0 1 4.9 6l-1 4.6a2.6 2.6 0 0 1-4.5 1.2L14.3 15H9.7l-2.1 2.8a2.6 2.6 0 0 1-4.5-1.2l-1-4.6A5 5 0 0 1 7 6Zm1 3v2H6v2h2v2h2v-2h2v-2h-2V9Zm8.5 0a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Zm-2 3a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Z"/></svg>"#;
pub const ICON_FLAME: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13.5 1s.7 2.6.7 4.7c0 2-1.3 3.6-3.3 3.6S7.6 7.7 7.6 5.7l.03-.4A11.6 11.6 0 0 0 5 13a7 7 0 0 0 14 0c0-5.1-2.4-9.6-5.5-12Zm-1.8 18c-1.8 0-3.2-1.4-3.2-3.1 0-1.6 1-2.7 2.8-3.1 1.8-.4 3.6-1.2 4.6-2.6.4 1.3.6 2.6.6 4A5 5 0 0 1 11.7 19Z"/></svg>"#;
pub const ICON_CALENDAR: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2V2h-2v2H9V2Zm-2 8h14v10H5Zm2 2v2h2v-2Zm4 0v2h2v-2Zm4 0v2h2v-2Z"/></svg>"#;
pub const ICON_HOME: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 2 12h3v8h5v-6h4v6h5v-8h3Z"/></svg>"#;
pub const ICON_SEARCH: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 2a8 8 0 0 1 6.32 12.9l5.39 5.4-1.41 1.4-5.4-5.39A8 8 0 1 1 10 2Zm0 2a6 6 0 1 0 0 12 6 6 0 0 0 0-12Z"/></svg>"#;
pub const ICON_TROPHY: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2h10v2h4v3a5 5 0 0 1-4.6 5A5 5 0 0 1 13 15.9V18h3v2H8v-2h3v-2.1A5 5 0 0 1 7.6 12 5 5 0 0 1 3 7V4h4Zm0 4H5v1a3 3 0 0 0 2 2.8Zm10 0v3.8A3 3 0 0 0 19 7V6Z"/></svg>"#;
pub const ICON_PEOPLE: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm7.5 0a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM9 13c-4 0-7 2-7 4.5V20h14v-2.5C16 15 13 13 9 13Zm7.6.1A5.6 5.6 0 0 1 18 17.5V20h4v-2.2c0-2.2-2.4-4.2-5.4-4.7Z"/></svg>"#;
pub const ICON_LINK: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10.6 13.4a1 1 0 0 1 0-1.4l.03-.03a1 1 0 0 1 1.4 1.4 2 2 0 0 0 0 2.83l-.01-.01a2 2 0 0 0 2.83 0l3.53-3.54a2 2 0 0 0 0-2.83 2 2 0 0 0-2.83 0l-.7.7a1 1 0 1 1-1.42-1.4l.71-.72a4 4 0 0 1 5.66 5.66l-3.54 3.54a4 4 0 0 1-5.66 0 4 4 0 0 1 0-5.66Zm2.8-2.8a1 1 0 0 1 0 1.4 1 1 0 0 1-1.4-1.4 2 2 0 0 0 0-2.83 2 2 0 0 0-2.83 0L5.64 11.3a2 2 0 0 0 0 2.83 2 2 0 0 0 2.83 0l.7-.7a1 1 0 0 1 1.42 1.4l-.71.72a4 4 0 0 1-5.66-5.66l3.54-3.54a4 4 0 0 1 5.66 0 4 4 0 0 1 0 5.66Z"/></svg>"#;
pub const ICON_CHEVRON: &str = r#"<svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="M7.4 8.6 12 13.2l4.6-4.6L18 10l-6 6-6-6Z"/></svg>"#;
pub const ICON_REFRESH: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M17.65 6.35A8 8 0 1 0 19.73 14h-2.08A6 6 0 1 1 12 6c1.66 0 3.14.69 4.22 1.78L13 11h7V4Z"/></svg>"#;
pub const ICON_CARDS: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 3h8v8H3Zm10 0h8v8h-8ZM3 13h8v8H3Zm10 0h8v8h-8Z"/></svg>"#;
pub const ICON_MONTH: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2v2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2V2h-2v2H9V2ZM5 9h3v3H5Zm5 0h4v3h-4Zm6 0h3v3h-3ZM5 14h3v3H5Zm5 0h4v3h-4Zm6 0h3v3h-3Z"/></svg>"#;
pub const ICON_LIVE: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="5"/></svg>"#;
pub const ICON_SHIELD: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2 4 5v6c0 5 3.4 9.7 8 11 4.6-1.3 8-6 8-11V5Zm-1.2 13.6-3.5-3.5 1.4-1.4 2.1 2.1 4.6-4.6 1.4 1.4Z"/></svg>"#;
pub const ICON_USER: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12a5 5 0 1 0 0-10 5 5 0 0 0 0 10Zm0 2c-5 0-9 2.5-9 5.5V22h18v-2.5c0-3-4-5.5-9-5.5Z"/></svg>"#;

/// Links a busy day of the month view to its card listing
type DayLink = Box<dyn Fn(&str) -> String>;

pub const ICON_CHECK: &str = r#"<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm-1.2 14.2L6.6 12l1.4-1.4 2.8 2.8 5.2-5.2 1.4 1.4Z"/></svg>"#;

static ASSETS: OnceLock<(String, String)> = OnceLock::new();

/// Content-hashed /static URLs of app.css and app.js (from the embedded files)
pub fn init_assets() {
    let _ = ASSETS.set((format!("/static/app.css?v={}", crate::assets::version("app.css")), format!("/static/app.js?v={}", crate::assets::version("app.js"))));
}

pub fn cover_url(image_id: &str, size: &str) -> String {
    if image_id.is_empty() { String::new() } else { cat!("https://images.igdb.com/igdb/image/upload/", size, "/", image_id, ".jpg") }
}

const HEAT_THRESHOLDS: [i64; 5] = [5, 15, 40, 100, 250];
const ANTICIPATED_HYPES: i64 = 5;
const TENTATIVE_PREVIEW: usize = 24;
const FIT_ESTIMATE_LIMIT: usize = 10;
const PRECISION_ORDER: [&str; 3] = ["month", "quarter", "year"];

pub fn heat_level(hypes: i64) -> usize {
    HEAT_THRESHOLDS.iter().filter(|min| hypes >= **min).count()
}

fn heat_bars(level: usize) -> String {
    let mut s = String::from(r#"<span class="heat-bars" aria-hidden="true">"#);
    for i in 0..HEAT_THRESHOLDS.len() {
        s.push_str(if i < level { r#"<i class="on"></i>"# } else { "<i></i>" });
    }
    s.push_str("</span>");
    s
}

fn heat_key(level: usize) -> String {
    format!("heat{level}")
}

fn heat_chip(g: &Game, ctx: &Ctx) -> String {
    let level = heat_level(g.hypes);
    if level == 0 {
        return String::new();
    }
    let label = esc(&cat!(ctx.t.s(&heat_key(level)), " · ", ctx.t.t("hypesOnIgdb", &[A::I(g.hypes)])));
    cat!(r#"<span class="heat-chip heat-"#, level.to_string(), r#"" role="img" title=""#, label, r#"" aria-label=""#, label, r#"">"#, heat_bars(level), "</span>")
}

/// The per-request view context of server.js
#[derive(Clone)]
pub struct Ctx {
    pub view_profile: String,
    pub view_discovery: String,
    pub t: Translator,
    pub user: Option<User>,
    pub friends_by_game: HashMap<i64, Vec<Person>>,
    pub is_admin: bool,
    pub today: String,
    pub from: String,
    pub path: String,
    pub query: Query,
    pub base_path: String,
    pub platforms: Vec<String>,
    pub filter_override: bool,
    pub all_platforms: Vec<String>,
    pub sync_note: String,
    pub view: String,
    pub title: String,
    pub top_title: String,
}

impl Ctx {
    fn view_of(&self, scope: &str) -> &str {
        if scope == "profile" { &self.view_profile } else { &self.view_discovery }
    }
}

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{(\w+)\}").unwrap());
static EMPHASIS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*(.+?)\*\*").unwrap());

/// fill: {name} placeholders become HTML fragments, the rest is escaped
fn fill(text: &str, fragments: &[(&str, &str)]) -> String {
    let mut out = String::from("<span>");
    let mut last = 0;
    for c in PLACEHOLDER.captures_iter(text) {
        let whole = c.get(0).unwrap();
        out.push_str(&esc(&text[last..whole.start()]));
        match fragments.iter().find(|(name, _)| *name == &c[1]) {
            Some((_, frag)) => out.push_str(frag),
            None => out.push_str(&esc(whole.as_str())),
        }
        last = whole.end();
    }
    out.push_str(&esc(&text[last..]));
    out.push_str("</span>");
    out
}

fn emphasize(text: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    for c in EMPHASIS.captures_iter(text) {
        let whole = c.get(0).unwrap();
        out.push_str(&esc(&text[last..whole.start()]));
        out.push_str(&cat!("<strong>", esc(&c[1]), "</strong>"));
        last = whole.end();
    }
    out.push_str(&esc(&text[last..]));
    out
}

fn filter_query(ctx: &Ctx) -> Vec<Kv> {
    if !ctx.filter_override {
        return Vec::new();
    }
    vec![kv("filtered", &["1"]), Kv { key: "platform".into(), vals: ctx.platforms.clone() }]
}

fn q(mut params: Vec<Kv>, extra: Vec<Kv>) -> String {
    params.extend(extra);
    query_string(&params)
}

fn login_query(path: &str) -> String {
    query_string(&[kv("return", &[path])])
}

fn filter_options(ctx: &Ctx) -> String {
    join(&ctx.all_platforms, |p| cat!(r#"<input type="hidden" name="option" value=""#, esc(p), r#"">"#))
}

fn reminder_label(g: &Game, t: &Translator) -> String {
    esc(&t.t(if g.reminded != 0 { "removeReminderFor" } else { "remindMeAbout" }, &[A::S(&g.name)]))
}

fn bell(g: &Game, ctx: &Ctx) -> String {
    let label = reminder_label(g, &ctx.t);
    if ctx.user.is_none() {
        return cat!(r#"<a class="bell" href="/login"#, esc(&login_query(&ctx.path)), r#"" title=""#, esc(&ctx.t.s("logInToRemind")), r#"" aria-label=""#, label, r#"">"#, ICON_BELL, "</a>");
    }
    let on = g.reminded != 0;
    cat!(r#"<button type="button" class="bell"#, when(on, " on"), r#"" data-game=""#, g.id.to_string(), r#"" aria-pressed=""#, if_else(on, "true", "false"), r#"" title=""#, label, r#"" aria-label=""#, label, r#"">"#, ICON_BELL, "</button>")
}

fn platform_list(g: &Game, t: &Translator) -> String {
    if g.platforms.is_empty() { cat!("<em>", esc(&t.s("platformsUnknown")), "</em>") } else { esc(&g.platforms.join(" / ")) }
}

fn friend_avatars(g: &Game, ctx: &Ctx) -> String {
    let Some(friends) = ctx.friends_by_game.get(&g.id) else { return String::new() };
    if friends.is_empty() {
        return String::new();
    }
    let names: Vec<&str> = friends.iter().map(|f| f.username.as_str()).collect();
    let label = esc(&ctx.t.t("alsoFollowing", &[A::S(&names.join(", "))]));
    let second = if friends.len() > 1 {
        cat!(r#"<span class="avatar small more-friends hue-"#, avatar_hue(&friends[1].username).to_string(), r#"" aria-hidden="true">+"#, (friends.len() - 1).to_string(), "</span>")
    } else {
        String::new()
    };
    cat!(
        r#"<details class="friends">
        <summary title=""#, label, r#"" aria-label=""#, label, r#"">"#, avatar(&friends[0].username, "small"), second, r#"</summary>
        <span class="friends-list">"#,
        join(friends, |f| cat!(r#"<a class="friends-person" href="/u/"#, esc(&encode_uri_component(&f.username)), r#"">"#, avatar(&f.username, "small"), "<span>", esc(&f.username), "</span></a>")),
        r#"</span>
    </details>"#
    )
}

#[derive(Default, Clone, Copy)]
struct CardOpts {
    wide: bool,
    show_day: bool,
    numbered: bool,
}

fn is_estimate(g: &Game) -> bool {
    !g.precision.is_empty() && g.precision != "day"
}

fn card(g: &Game, ctx: &Ctx, o: CardOpts) -> String {
    let t = &ctx.t;
    let cover = cover_url(&g.cover, "t_cover_big");
    let art = if o.wide { cover_url(&g.art, "t_screenshot_big") } else { String::new() };
    let heat = heat_level(g.hypes);
    let tentative = !g.day.is_empty() && is_estimate(g);
    let day_text = if tentative {
        t.estimate_label(&g.precision, &g.day, true)
    } else if !g.day.is_empty() {
        if o.show_day { t.day_label(&g.day, &ctx.today) } else { String::new() }
    } else if o.show_day {
        t.s("noDateYet")
    } else {
        String::new()
    };
    let href = esc(if g.url.is_empty() { "#" } else { &g.url });
    let id = g.id.to_string();
    let cover_link = |class_name: &str, image: &str, badges: bool| -> String {
        let mut s = cat!(r#"<a class=""#, esc(class_name), if badges && heat != 0 { format!(" heat-{heat}") } else { String::new() }, r#"" href=""#, href, r#"" target="_blank" rel="noopener" data-game-detail=""#, id, "\">\n            ");
        if !image.is_empty() {
            s.push_str(&cat!(r#"<img src=""#, esc(image), r#"" alt=""#, esc(&t.t("cover", &[A::S(&g.name)])), r#"" loading="lazy">"#));
        } else {
            s.push_str(&cat!(r#"<span class="noimg">"#, ICON_PAD, "<span>", esc(&t.s("noImage")), "</span></span>"));
        }
        s.push_str("\n            ");
        if badges {
            if heat != 0 {
                s.push_str(&cat!(r#"<span class="badge heat heat-"#, heat.to_string(), r#"" title=""#, esc(&t.t("hypesOnIgdb", &[A::I(g.hypes)])), r#"">"#, ICON_FLAME, heat_bars(heat), esc(&t.s(&heat_key(heat))), "</span>"));
            }
            s.push_str("\n            ");
            if o.numbered && g.position != 0 {
                s.push_str(&cat!(r#"<span class="badge order" title=""#, esc(&t.t("shownAs", &[A::I(g.position)])), r##"">#"##, g.position.to_string(), "</span>"));
            }
        }
        s.push_str("\n        </a>");
        s
    };
    let media = if !art.is_empty() {
        cat!(r#"<div class="feature-media">"#, cover_link("cover art", &art, true), if cover.is_empty() { String::new() } else { cover_link("cover", &cover, false) }, "</div>")
    } else {
        cover_link("cover", &cover, true)
    };
    let when_html = if day_text.is_empty() {
        String::new()
    } else {
        cat!(r#"<p class="when"#, when(tentative, " est"), "\"", if tentative { cat!(r#" title=""#, esc(&t.s("tentativeDate")), "\"") } else { String::new() }, ">", ICON_CALENDAR, "<span>", esc(&day_text), "</span></p>")
    };
    let play = if !g.video.is_empty() {
        cat!(r#"<a class="play" href="https://www.youtube.com/watch?v="#, esc(&g.video), r#"" target="_blank" rel="noopener" title=""#, esc(&t.s("watchTrailer")), r#"" aria-label=""#, esc(&t.t("watchTrailerOf", &[A::S(&g.name)])), r#"">"#, ICON_PLAY, "</a>")
    } else {
        cat!(r#"<span class="play disabled" aria-hidden="true">"#, ICON_PLAY, "</span>")
    };
    cat!(
        r#"<article class="card"#, when(o.wide, " wide"), "\">\n        ", media, r#"
        <div class="meta">
            <h3><span>"#, esc(&g.name), r#"</span></h3>
            <p class="platforms">"#, ICON_PAD, "<span>", platform_list(g, t), "</span></p>\n            ", when_html, r#"
            <div class="actions">
                "#, play, "\n                ", bell(g, ctx), "\n                ", friend_avatars(g, ctx), r#"
            </div>
        </div>
    </article>"#
    )
}

#[derive(Default, Clone)]
pub struct GridOpts {
    pub feature: bool,
    pub show_day: bool,
    pub numbered: bool,
    pub page_key: String,
    pub descending: bool,
}

fn grid(games: &[&Game], ctx: &Ctx, o: &GridOpts) -> String {
    let mut featured: Vec<i64> = Vec::new();
    if o.feature {
        for g in games {
            if featured.len() == 2 {
                break;
            }
            if g.hypes >= ANTICIPATED_HYPES && !g.art.is_empty() && (g.precision.is_empty() || g.precision == "day") {
                featured.push(g.id);
            }
        }
    }
    let cards = |list: &[&Game]| join(list, |g| card(g, ctx, CardOpts { wide: featured.contains(&g.id), show_day: o.show_day, numbered: o.numbered }));
    if featured.is_empty() {
        return cat!(r#"<div class="grid">"#, cards(games), "</div>");
    }
    let (top, rest): (Vec<&Game>, Vec<&Game>) = games.iter().partition(|g| featured.contains(&g.id));
    cat!(r#"<div class="grid featured">"#, cards(&top), "</div>", if rest.is_empty() { String::new() } else { cat!(r#"<div class="grid">"#, cards(&rest), "</div>") })
}

fn view_toggle(ctx: &Ctx, scope: &str) -> String {
    let current = ctx.view_of(scope);
    let option = |view: &str, label: String, icon: &str| {
        let label = esc(&label);
        cat!(r#"<button type="submit" name="view" value=""#, view, r#"" class=""#, when(current == view, "active"), r#"" aria-pressed=""#, if_else(current == view, "true", "false"), r#"" title=""#, label, r#"" aria-label=""#, label, r#"">"#, icon, "</button>")
    };
    cat!(
        r#"<form method="post" action="/view" class="view-toggle">
        <input type="hidden" name="scope" value=""#, esc(scope), r#"">
        <input type="hidden" name="return" value=""#, esc(&ctx.path), "\">\n        ",
        option("grid", ctx.t.s("viewGrid"), ICON_CARDS), option("month", ctx.t.s("viewMonth"), ICON_MONTH), "\n    </form>"
    )
}

fn games_view(games: &[&Game], ctx: &Ctx, scope: &str, o: GridOpts) -> String {
    if ctx.view_of(scope) == "month" {
        month_calendar(games, ctx, MonthOpts { descending: o.descending, page_key: o.page_key.clone(), ..MonthOpts::default() })
    } else {
        grid(games, ctx, &o)
    }
}

fn mini_game(g: &Game, ctx: &Ctx) -> String {
    let cover = cover_url(&g.cover, "t_cover_small");
    let label = reminder_label(g, &ctx.t);
    let on = g.reminded != 0;
    let bell_control = if ctx.user.is_some() {
        cat!(r#"<button type="button" class="bell mini"#, when(on, " on"), r#"" data-game=""#, g.id.to_string(), r#"" aria-pressed=""#, if_else(on, "true", "false"), r#"" title=""#, label, r#"" aria-label=""#, label, r#"">"#, ICON_BELL, "</button>")
    } else {
        cat!(r#"<a class="bell mini" href="/login"#, esc(&login_query(&ctx.path)), r#"" title=""#, esc(&ctx.t.s("logInToRemind")), r#"" aria-label=""#, label, r#"">"#, ICON_BELL, "</a>")
    };
    let estimate = if !g.day.is_empty() && is_estimate(g) { ctx.t.estimate_label(&g.precision, &g.day, true) } else { String::new() };
    let href = esc(if g.url.is_empty() { "#" } else { &g.url });
    let img = if cover.is_empty() { ICON_PAD.to_string() } else { cat!(r#"<img src=""#, esc(&cover), r#"" alt="" loading="lazy">"#) };
    let title = if estimate.is_empty() { g.name.clone() } else { cat!(g.name, " (", estimate, ")") };
    let id = g.id.to_string();
    cat!(
        r#"<div class="mini-game"#, when(!estimate.is_empty(), " estimate"), "\"",
        if estimate.is_empty() { String::new() } else { cat!(r#" title=""#, esc(&ctx.t.s("tentativeDate")), ": ", esc(&estimate), "\"") },
        r#">
        <a class="mini-cover" href=""#, href, r#"" target="_blank" rel="noopener" data-game-detail=""#, id, r#"">"#, img, r#"</a>
        <a class="mini-name" href=""#, href, r#"" target="_blank" rel="noopener" data-game-detail=""#, id, r#"" title=""#, esc(&title), r#"">"#, esc(&g.name), "</a>\n        ",
        friend_avatars(g, ctx), heat_chip(g, ctx), bell_control, "\n    </div>"
    )
}

fn agenda_row(g: &Game, ctx: &Ctx) -> String {
    let cover = cover_url(&g.cover, "t_cover_small");
    let href = esc(if g.url.is_empty() { "#" } else { &g.url });
    let img = if cover.is_empty() { ICON_PAD.to_string() } else { cat!(r#"<img src=""#, esc(&cover), r#"" alt="" loading="lazy">"#) };
    let id = g.id.to_string();
    cat!(
        r#"<div class="agenda-row">
        <a class="agenda-cover" href=""#, href, r#"" target="_blank" rel="noopener" data-game-detail=""#, id, r#"">"#, img, r#"</a>
        <a class="agenda-name" href=""#, href, r#"" target="_blank" rel="noopener" data-game-detail=""#, id, r#""><strong>"#, esc(&g.name), "</strong><small>", platform_list(g, &ctx.t), "</small></a>\n        ",
        friend_avatars(g, ctx), heat_chip(g, ctx), "\n        ", bell(g, ctx), "\n    </div>"
    )
}

struct AgendaGroup<'a> {
    month: String,
    label: String,
    today: bool,
    estimate: bool,
    games: Vec<&'a Game>,
}

fn agenda_group<'a>(month: String, label: String, today: bool, estimate: bool, games: Vec<&'a Game>) -> AgendaGroup<'a> {
    AgendaGroup { month, label, today, estimate, games }
}

fn agenda(groups: &[AgendaGroup], ctx: &Ctx) -> String {
    if groups.is_empty() {
        return cat!(r#"<p class="agenda-empty">"#, esc(&ctx.t.s("noGamesThisMonth")), "</p>");
    }
    cat!(
        r#"<div class="agenda">"#,
        join(groups, |g| {
            if !g.month.is_empty() {
                return cat!(r#"<h3 class="agenda-month">"#, esc(&g.month), "</h3>");
            }
            let head = if g.label.is_empty() {
                String::new()
            } else {
                cat!(r#"<h4 class="agenda-date"#, when(g.today, " today"), when(g.estimate, " estimate"), "\">", esc(&g.label), "</h4>")
            };
            cat!("<section class=\"agenda-group\">\n        ", head, "\n        ", join(&g.games, |game| agenda_row(game, ctx)), "\n    </section>")
        }),
        "</div>"
    )
}

#[derive(Default)]
struct MonthOpts {
    month: String,
    descending: bool,
    day_link: Option<DayLink>,
    page_key: String,
    previous_next: Option<(String, String)>,
    fit: bool,
}

fn month_calendar(games: &[&Game], ctx: &Ctx, o: MonthOpts) -> String {
    let t = &ctx.t;
    // month key -> day -> games
    let mut by_month: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<&Game>>> = Default::default();
    let mut undated: Vec<&Game> = Vec::new();
    for g in games {
        if g.day.is_empty() {
            undated.push(g);
            continue;
        }
        let day = if is_estimate(g) { estimate_start(&g.precision, &g.day) } else { g.day.clone() };
        by_month.entry(day[0..7].to_string()).or_default().entry(day).or_default().push(g);
    }
    for days in by_month.values_mut() {
        for list in days.values_mut() {
            list.sort_by(|a, b| by_hotness(a, b));
        }
    }
    if !o.month.is_empty() {
        by_month.entry(o.month[0..7].to_string()).or_default();
    }
    let current = ctx.today[0..7].to_string();
    if !o.page_key.is_empty() && !by_month.is_empty() {
        let first = by_month.keys().next().unwrap().clone();
        let mut last = by_month.keys().next_back().unwrap().clone();
        if last <= current {
            last = current.clone();
        }
        let mut key = if first < current { first } else { current.clone() };
        while key <= last {
            by_month.entry(key.clone()).or_default();
            key = add_days(&cat!(key, "-01"), 31)[0..7].to_string();
        }
    }
    let mut keys: Vec<String> = by_month.keys().cloned().collect();
    if o.descending {
        keys.reverse();
    }
    let mut shown: Vec<String> = keys.clone();
    let mut arrows: Option<(String, String)> = o.previous_next.clone();
    if !o.page_key.is_empty() && !keys.is_empty() {
        let param = cat!("m_", o.page_key);
        let requested = ctx.query.single(&param).and_then(|v| keys.iter().position(|k| k == v));
        let index = requested.unwrap_or_else(|| keys.iter().position(|k| *k == current).unwrap_or(0));
        shown = vec![keys[index].clone()];
        let link = |key: &str| {
            let mut params: Vec<Kv> = ctx.query.entries.iter().filter(|e| e.key != param).cloned().collect();
            params.push(kv(&param, &[key]));
            cat!(ctx.base_path, "?", serialize_params(&params), "#months-", o.page_key)
        };
        if keys.len() > 1 {
            let previous = if index > 0 { link(&keys[index - 1]) } else { String::new() };
            let next = if index + 1 < keys.len() { link(&keys[index + 1]) } else { String::new() };
            arrows = Some((previous, next));
        }
    }
    let label = |key: &str| t.month_year_utc(key);
    let arrow = |href: &str, text: &str, name: String| {
        if href.is_empty() {
            cat!(r#"<span class="month-arrow inactive" aria-hidden="true">"#, text, "</span>")
        } else {
            let name = esc(&name);
            cat!(r#"<a class="month-arrow" href=""#, esc(href), r#"" aria-label=""#, name, r#"" title=""#, name, r#"">"#, text, "</a>")
        }
    };
    let navigation = match &arrows {
        Some((previous, next)) => cat!(r#"<nav class="month-nav">"#, arrow(previous, "←", t.s("previousMonth")), arrow(next, "→", t.s("nextMonth")), "</nav>"),
        None => String::new(),
    };
    let legend = cat!(r#"<span class="month-legend"><span class="legend-item">"#, esc(&t.s("legendConfirmed")), r#"</span><span class="legend-item estimate">"#, esc(&t.s("legendEstimate")), "</span></span>");
    let mut weekdays = String::new();
    for i in 0..7 {
        weekdays.push_str(&cat!(r#"<div class="month-weekday">"#, esc(t.weekday_short(&add_days("2024-01-01", i))), "</div>"));
    }
    const BLANK: &str = r#"<div class="month-cell blank"></div>"#;
    let empty_days = std::collections::BTreeMap::new();
    let month_grid = |key: &String| -> String {
        let days = by_month.get(key).unwrap_or(&empty_days);
        let first = cat!(key, "-01");
        let offset = (parse_day(&first).weekday().num_days_from_sunday() as usize + 6) % 7;
        let length = atoi(&add_days(&cat!(add_days(&first, 31)[0..7], "-01"), -1)[8..10]);
        let mut cells = String::new();
        let mut count = 0;
        for _ in 0..offset {
            cells.push_str(BLANK);
            count += 1;
        }
        let no_games: Vec<&Game> = Vec::new();
        for d in 1..=length {
            let day = format!("{key}-{d:02}");
            let list = days.get(&day).unwrap_or(&no_games);
            let hidden: Vec<&Game> = if o.fit { list.iter().copied().filter(|g| is_estimate(g)).skip(FIT_ESTIMATE_LIMIT).collect() } else { Vec::new() };
            let shown_games: Vec<&Game> = if hidden.is_empty() { list.clone() } else { list.iter().copied().filter(|g| !hidden.iter().any(|h| std::ptr::eq(*h, *g))).collect() };
            let more_href = match (&o.day_link, hidden.first()) {
                (Some(f), Some(h)) => f(&h.day),
                _ => String::new(),
            };
            let more = if hidden.is_empty() {
                String::new()
            } else {
                let text = esc(&t.t("moreOnDay", &[A::I(hidden.len() as i64)]));
                if more_href.is_empty() { cat!(r#"<span class="month-more">"#, text, "</span>") } else { cat!(r#"<a class="month-more" href=""#, esc(&more_href), r#"">"#, text, "</a>") }
            };
            cells.push_str(&cat!(
                r#"<div class="month-cell"#, when(day == ctx.today, " today"), when(list.is_empty(), " no-games"), "\">\n                <span class=\"month-day\">", d.to_string(), "</span>\n                ",
                join(&shown_games, |g| mini_game(g, ctx)), "\n                ", more, "\n            </div>"
            ));
            count += 1;
        }
        while count < 42 {
            cells.push_str(BLANK);
            count += 1;
        }
        cat!(
            "<div class=\"month\">\n            <div class=\"month-head\"><h3 class=\"month-title\">", esc(&label(key)), "</h3>", legend, navigation,
            "</div>\n            <div class=\"month-grid\">", weekdays, cells, "</div>\n        </div>"
        )
    };
    let mut groups: Vec<AgendaGroup> = Vec::new();
    for key in &keys {
        let days = &by_month[key];
        if o.previous_next.is_none() && !days.is_empty() {
            groups.push(agenda_group(label(key), String::new(), false, false, Vec::new()));
        }
        let mut day_keys: Vec<&String> = days.keys().collect();
        if o.descending {
            day_keys.reverse();
        }
        for day in day_keys {
            let list = &days[day];
            let exact: Vec<&Game> = list.iter().copied().filter(|g| !is_estimate(g)).collect();
            if !exact.is_empty() {
                groups.push(agenda_group(String::new(), t.day_label(day, &ctx.today), *day == ctx.today, false, exact));
            }
            let mut estimates: Vec<(String, Vec<&Game>)> = Vec::new();
            for g in list.iter().copied().filter(|g| is_estimate(g)) {
                let name = t.estimate_label(&g.precision, &g.day, true);
                match estimates.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, games)) => games.push(g),
                    None => estimates.push((name, vec![g])),
                }
            }
            for (name, games) in estimates {
                groups.push(agenda_group(String::new(), name, false, true, games));
            }
        }
    }
    if !undated.is_empty() {
        if o.previous_next.is_none() {
            groups.push(agenda_group(t.s("noDateYet"), String::new(), false, false, Vec::new()));
            groups.push(agenda_group(String::new(), String::new(), false, true, undated.clone()));
        } else {
            groups.push(agenda_group(String::new(), t.s("noDateYet"), false, true, undated.clone()));
        }
    }
    let undated_html = if undated.is_empty() {
        String::new()
    } else {
        cat!(r#"<div class="month-tentative undated"><span class="chip">"#, esc(&t.s("noDateYet")), "</span>", join(&undated, |g| cat!(r#"<span class="tentative-item">"#, mini_game(g, ctx), "</span>")), "</div>")
    };
    cat!(
        r#"<div class="months"#, when(o.previous_next.is_some(), " keep-nav"), when(o.fit, " fit"), "\"",
        if o.page_key.is_empty() { String::new() } else { cat!(r#" id="months-"#, esc(&o.page_key), "\"") },
        ">", join(&shown, month_grid), "\n        ", undated_html, "\n        ", agenda(&groups, ctx), "\n    </div>"
    )
}

fn calendar_nav(ctx: &Ctx) -> String {
    let t = &ctx.t;
    cat!(
        r#"<details class="calendar-nav" data-remember="calendar-platforms">
        <summary class="nav-row"#, when(ctx.view == "calendar", " active"), r#"">
            <a class="nav" href="/"#, esc(&q(filter_query(ctx), vec![])), r#"">"#, ICON_HOME, "<span>", esc(&t.s("calendar")), r#"</span></a>
            <span class="nav-toggle" title=""#, esc(&t.s("platforms")), r#"" aria-label=""#, esc(&t.s("platforms")), r#"">"#, ICON_CHEVRON, r#"</span>
        </summary>
        <form method="post" action="/filters" class="filter-form">
            <input type="hidden" name="destination" value=""#, if_else(ctx.base_path == "/hot", "/hot", "/"), "\">\n            ",
        if ctx.from.is_empty() { String::new() } else { cat!(r#"<input type="hidden" name="from" value=""#, esc(&ctx.from), "\">") },
        "\n            ", filter_options(ctx), "\n            ",
        join(&ctx.all_platforms, |p| cat!(r#"<label><input type="checkbox" name="platform" value=""#, esc(p), "\"", when(ctx.platforms.contains(p), " checked"), "><span>", esc(p), "</span></label>")),
        "\n            <noscript><button type=\"submit\">", esc(&t.s("apply")), "</button></noscript>\n        </form>\n    </details>"
    )
}

fn nav_link(href: &str, label: &str, icon: &str, active: bool) -> String {
    cat!(r#"<a class="nav"#, when(active, " active"), r#"" href=""#, esc(href), r#"">"#, icon, "<span>", esc(label), "</span></a>")
}

fn sidebar(ctx: &Ctx) -> String {
    let t = &ctx.t;
    let account = match &ctx.user {
        Some(u) => cat!(
            "\n                <a class=\"nav", when(ctx.view == "profile", " active"), "\" href=\"/u/", esc(&encode_uri_component(&u.username)), "\">", avatar(&u.username, "small"), "<span>", esc(&u.username), "</span></a>\n                ",
            if ctx.is_admin { nav_link("/admin", &t.s("admin"), ICON_SHIELD, ctx.view == "admin") } else { String::new() },
            "\n                <form method=\"post\" action=\"/logout\"><button class=\"nav linkish\" type=\"submit\">", ICON_USER, "<span>", esc(&t.s("logOut")), "</span></button></form>"
        ),
        None => cat!(r#"<a class="nav" href="/login"#, esc(&login_query(&ctx.path)), r#"">"#, ICON_USER, "<span>", esc(&t.s("logIn")), "</span></a>"),
    };
    cat!(
        r#"<aside class="sidebar">
        <a class="logo" href="/" aria-label=""#, esc(&t.s("home")), r#""><span class="mark"><i></i><i></i><i></i></span><span>gamereleases</span></a>
        <nav>
            "#, calendar_nav(ctx), "\n            ",
        nav_link(&cat!("/hot", q(filter_query(ctx), vec![])), &t.s("hot"), ICON_FLAME, ctx.view == "hot"), "\n            ",
        nav_link("/events", &t.s("events"), ICON_TROPHY, ctx.view == "events"), "\n            ",
        nav_link("/search", &t.s("search"), ICON_SEARCH, ctx.view == "search"), "\n            ",
        nav_link("/people", &t.s("people"), ICON_PEOPLE, ctx.view == "people"), r#"
        </nav>
        <div class="account">
            <div class="group-title small">"#, esc(&t.s("account")), "</div>\n            ", account, "\n        </div>\n    </aside>"
    )
}

fn tab(href: &str, label: &str, icon: &str, active: bool) -> String {
    cat!(r#"<a class="tab"#, when(active, " active"), r#"" href=""#, esc(href), "\"", when(active, r#" aria-current="page""#), ">", icon, "<span>", esc(label), "</span></a>")
}

fn tabbar(ctx: &Ctx) -> String {
    let t = &ctx.t;
    let (account_tab, sheet) = match &ctx.user {
        Some(u) => (
            cat!(r#"<button type="button" class="tab"#, when(ctx.view == "profile" || ctx.view == "admin", " active"), r#"" data-open-dialog="account-sheet" aria-haspopup="dialog">"#, avatar(&u.username, "small"), "<span>", esc(&t.s("account")), "</span></button>"),
            cat!(
                r#"<dialog id="account-sheet" class="modal sheet" aria-label=""#, esc(&t.s("account")), "\">\n        <a class=\"sheet-item\" href=\"/u/", esc(&encode_uri_component(&u.username)), "\">", avatar(&u.username, ""), "<span>", esc(&u.username), "</span></a>\n        ",
                if ctx.is_admin { cat!(r#"<a class="sheet-item" href="/admin">"#, ICON_SHIELD, "<span>", esc(&t.s("admin")), "</span></a>") } else { String::new() },
                "\n        <form method=\"post\" action=\"/logout\"><button class=\"sheet-item\" type=\"submit\">", ICON_USER, "<span>", esc(&t.s("logOut")), "</span></button></form>\n    </dialog>"
            ),
        ),
        None => (tab(&cat!("/login", login_query(&ctx.path)), &t.s("logIn"), ICON_USER, false), String::new()),
    };
    cat!(
        r#"<nav class="tabbar" aria-label=""#, esc(&t.s("navigation")), "\">\n        ",
        tab(&cat!("/", q(filter_query(ctx), vec![])), &t.s("calendar"), ICON_HOME, ctx.view == "calendar"), "\n        ",
        tab(&cat!("/hot", q(filter_query(ctx), vec![])), &t.s("hot"), ICON_FLAME, ctx.view == "hot"), "\n        ",
        tab("/events", &t.s("events"), ICON_TROPHY, ctx.view == "events"), "\n        ",
        tab("/search", &t.s("search"), ICON_SEARCH, ctx.view == "search"), "\n        ",
        tab("/people", &t.s("people"), ICON_PEOPLE, ctx.view == "people"), "\n        ",
        account_tab, "\n    </nav>\n    ", sheet
    )
}

fn topbar(ctx: &Ctx) -> String {
    let title = if ctx.view == "calendar" {
        ctx.t.s("calendar")
    } else if !ctx.top_title.is_empty() {
        ctx.top_title.clone()
    } else {
        ctx.title.clone()
    };
    cat!(
        "<header class=\"topbar\">\n        <div class=\"title\">", esc(&title), "</div>\n        ",
        if ctx.view == "calendar" { view_toggle(ctx, "discovery") } else { String::new() }, "\n    </header>"
    )
}

pub fn layout(ctx: &Ctx, content: &str) -> String {
    let (css, js) = ASSETS.get().expect("assets initialised");
    cat!(
        r#"<!doctype html><html lang=""#, ctx.t.locale, r#"">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>"#, if ctx.title.is_empty() { String::new() } else { esc(&cat!(ctx.title, " · ")) }, r#"gamereleases</title>
<link rel="stylesheet" href=""#, esc(css), r#"">
<link rel="icon" href="/static/icon.svg" type="image/svg+xml">
<script src=""#, esc(js), r#"" defer></script>
</head>
<body>
<div class="shell">
    "#, sidebar(ctx), "\n    <main>\n        ", topbar(ctx), "\n        \n        ", content, "\n    </main>\n</div>\n", tabbar(ctx),
        "\n<dialog id=\"game-dialog\" class=\"modal game-modal\" tabindex=\"-1\" aria-label=\"", esc(&ctx.t.s("gameDetails")), "\"></dialog>\n</body>\n</html>"
    )
}

fn tentative_group(day: &str, precision: &str, games: &[&Game], ctx: &Ctx, show_all: bool) -> String {
    let t = &ctx.t;
    let shown = if !show_all && games.len() > TENTATIVE_PREVIEW { &games[..TENTATIVE_PREVIEW] } else { games };
    let more = if shown.len() < games.len() {
        cat!(
            r#"<a class="more" href="/"#, esc(&q(vec![kv("from", &[day]), kv("days", &["1"]), kv("all", &["1"])], filter_query(ctx))), r#"">"#,
            esc(&t.t("showAll", &[A::I(games.len() as i64), A::S(&t.estimate_label(precision, day, true))])), "</a>"
        )
    } else {
        String::new()
    };
    cat!(
        "<div class=\"tentative\">\n        <h3><span>", esc(&t.s("tentativeDates")), "</span><span class=\"chip\">", esc(&t.estimate_label(precision, day, false)),
        "</span><small class=\"count\">", esc(&t.t("gameCount", &[A::I(games.len() as i64)])), "</small></h3>\n        ",
        grid(shown, ctx, &GridOpts::default()), "\n        ", more, "\n    </div>"
    )
}

pub fn calendar_page(ctx: &Ctx, releases: &[Game], days: i64, show_all: bool, month: &str, first_day: &str, last_day: &str) -> String {
    let t = &ctx.t;
    let refs: Vec<&Game> = releases.iter().collect();
    if !month.is_empty() {
        let previous = cat!(add_days(month, -1)[0..7], "-01");
        let next = cat!(add_days(month, 31)[0..7], "-01");
        let fq = filter_query(ctx);
        let fq2 = fq.clone();
        let pn = (cat!("/", q(vec![kv("from", &[&previous])], fq.clone())), cat!("/", q(vec![kv("from", &[&next])], fq.clone())));
        return layout(
            ctx,
            &month_calendar(
                &refs,
                ctx,
                MonthOpts {
                    month: month.to_string(),
                    fit: true,
                    day_link: Some(Box::new(move |day: &str| cat!("/", q(vec![kv("from", &[day]), kv("days", &["1"]), kv("all", &["1"]), kv("layout", &["grid"])], fq2.clone())))),
                    previous_next: Some(pn),
                    ..MonthOpts::default()
                },
            ),
        );
    }
    struct Bucket<'a> {
        day: String,
        exact: Vec<&'a Game>,
        tentative: Vec<(String, Vec<&'a Game>)>,
    }
    let mut buckets: Vec<Bucket> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for g in releases {
        let i = *index.entry(g.day.as_str()).or_insert_with(|| {
            buckets.push(Bucket { day: g.day.clone(), exact: Vec::new(), tentative: Vec::new() });
            buckets.len() - 1
        });
        let b = &mut buckets[i];
        if !is_estimate(g) {
            b.exact.push(g);
        } else {
            match b.tentative.iter_mut().find(|(p, _)| *p == g.precision) {
                Some((_, list)) => list.push(g),
                None => b.tentative.push((g.precision.clone(), vec![g])),
            }
        }
    }
    let later = add_days(&ctx.from, days);
    let earlier = add_days(&ctx.from, -days);
    let days_param = if days == 14 { String::new() } else { days.to_string() };
    let empty = if buckets.is_empty() {
        cat!(
            r#"<p class="empty">"#, esc(&t.t("noReleasesBetween", &[A::S(&t.short_day_label(&ctx.from)), A::S(&t.short_day_label(&add_days(&later, -1)))])),
            if ctx.sync_note.is_empty() { String::new() } else { cat!(". ", esc(&ctx.sync_note)) }, ".</p>"
        )
    } else {
        String::new()
    };
    let tomorrow = add_days(&ctx.today, 1);
    let sections = join(&buckets, |b| {
        let small = if b.day != ctx.today && b.day != tomorrow { String::new() } else { cat!("<small>", esc(&t.short_day_label(&b.day)), "</small>") };
        let mut tent = String::new();
        for p in PRECISION_ORDER {
            if let Some((_, games)) = b.tentative.iter().find(|(x, _)| x == p) {
                tent.push_str(&tentative_group(&b.day, p, games, ctx, show_all));
            }
        }
        cat!(
            "<section class=\"day\">\n            <h2><span>", esc(&t.day_label(&b.day, &ctx.today)), "</span>", small,
            if b.exact.is_empty() { String::new() } else { cat!(r#"<small class="count">"#, esc(&t.t("gameCount", &[A::I(b.exact.len() as i64)])), "</small>") },
            "</h2>\n            ", if b.exact.is_empty() { String::new() } else { grid(&b.exact, ctx, &GridOpts { feature: true, ..GridOpts::default() }) },
            "\n            ", tent, "\n        </section>"
        )
    });
    let later_link = if !last_day.is_empty() && later.as_str() <= last_day {
        cat!(r#"<a href="/"#, esc(&q(vec![kv("from", &[&later]), kv("days", &[&days_param])], filter_query(ctx))), r#"" data-later>"#, esc(&t.short_day_label(&later)), " →</a>")
    } else {
        String::new()
    };
    let content = cat!(
        "\n        ", empty, "\n        <div class=\"calendar-days\">", sections, "</div>\n        <nav class=\"pager\" data-endless>\n            <a href=\"/",
        esc(&q(vec![kv("from", &[&earlier]), kv("days", &[&days_param])], filter_query(ctx))), "\"",
        when(!first_day.is_empty() && first_day < ctx.from.as_str(), " data-earlier"), ">← ", esc(&t.short_day_label(&earlier)), "</a>\n            ", later_link, "\n        </nav>"
    );
    layout(ctx, &content)
}

pub fn hot_page(ctx: &Ctx, releases: &[Game]) -> String {
    let t = &ctx.t;
    let refs: Vec<&Game> = releases.iter().collect();
    let content = if !releases.is_empty() {
        cat!(
            r#"<section class="day"><h2><span>"#, esc(&t.s("mostAnticipated")), "</span>", view_toggle(ctx, "discovery"), r#"<small class="count">"#,
            esc(&t.t("nextN", &[A::I(releases.len() as i64)])), "</small></h2>",
            games_view(&refs, ctx, "discovery", GridOpts { show_day: true, page_key: "hot".into(), ..GridOpts::default() }), "</section>"
        )
    } else {
        cat!(r#"<p class="empty">"#, esc(&t.s("nothingUpcoming")), if ctx.sync_note.is_empty() { String::new() } else { cat!(". ", esc(&ctx.sync_note)) }, ".</p>")
    };
    layout(ctx, &content)
}

// People -----------------------------------------------------------------------------------

pub fn avatar_hue(username: &str) -> u32 {
    let mut hash: u32 = 0;
    for c in username.chars() {
        hash = hash.wrapping_mul(31).wrapping_add(c as u32);
    }
    hash % 8
}

fn initials(username: &str) -> String {
    let words: Vec<&str> = username.trim().split(|c: char| c.is_whitespace() || c == '.' || c == '_' || c == '-').filter(|w| !w.is_empty()).collect();
    let mut out = match words.first() {
        Some(w) => w.chars().next().unwrap().to_string(),
        None => "?".to_string(),
    };
    if words.len() > 1 {
        out.push(words[words.len() - 1].chars().next().unwrap());
    }
    out.to_uppercase()
}

fn avatar(username: &str, size: &str) -> String {
    cat!(r#"<span class="avatar hue-"#, avatar_hue(username).to_string(), if size.is_empty() { String::new() } else { cat!(" ", size) }, r#"" aria-hidden="true">"#, esc(&initials(username)), "</span>")
}

fn follow_button(id: i64, username: &str, followed: bool, ctx: &Ctx, return_to: &str) -> String {
    let t = &ctx.t;
    let Some(user) = &ctx.user else {
        return cat!(r#"<a class="button follow-form" href="/login"#, esc(&login_query(return_to)), r#"">"#, esc(&t.s("follow")), "</a>");
    };
    if id == user.id {
        return String::new();
    }
    cat!(
        r#"<form method="post" action="/u/"#, esc(&encode_uri_component(username)), r#"/follow" class="follow-form">
        <input type="hidden" name="enabled" value=""#, if_else(followed, "0", "1"), r#"">
        <input type="hidden" name="return" value=""#, esc(return_to), r#"">
        <button type="submit" class=""#, when(followed, "secondary following"), r#"" aria-pressed=""#, if_else(followed, "true", "false"), r#"">"#,
        esc(&if followed { t.s("following") } else { t.s("follow") }), "</button>\n    </form>"
    )
}

fn upcoming_games(games: &[Game]) -> Vec<&Game> {
    games.iter().filter(|g| !g.day.is_empty()).chain(games.iter().filter(|g| g.day.is_empty() && g.past_day.is_empty())).collect()
}

fn released_games(games: &[Game]) -> Vec<Game> {
    let mut out: Vec<Game> = games.iter().filter(|g| g.day.is_empty() && !g.past_day.is_empty()).cloned().collect();
    out.sort_by(|a, b| b.past_day.cmp(&a.past_day));
    for g in &mut out {
        g.day = g.past_day.clone();
        g.precision = "day".into();
    }
    out
}

pub struct SharedEntry {
    pub person: Person,
    pub games: Vec<Game>,
}

#[derive(Default)]
pub struct ProfileOpts {
    pub own: bool,
    pub following: Vec<Person>,
    pub shared: Vec<SharedEntry>,
    pub ics_url: String,
    pub google_calendar_url: String,
    pub mail_user: Option<User>,
    pub followers: Option<Vec<Person>>,
    pub account_url: String,
    pub admin_url: String,
    pub calendar_regenerated: bool,
}

#[allow(clippy::too_many_arguments)]
fn mail_panel(ctx: &Ctx, user: &User, action: &str, api_url: &str, return_to: &str, account_url: &str, admin_view: bool, admin_url: &str) -> String {
    let t = &ctx.t;
    let email = if user.email.is_empty() { t.s("noAddress") } else { user.email.clone() };
    let change = if admin_view {
        if admin_url.is_empty() {
            String::new()
        } else {
            cat!(r#"<a class="button secondary" href=""#, esc(admin_url), r#"" target="_blank" rel="noopener">"#, esc(&t.s("editInKeycloak")), "</a>")
        }
    } else if !account_url.is_empty() {
        cat!(r#"<a class="button secondary" href=""#, esc(account_url), r#"">"#, esc(&t.s("changeEmail")), "</a>")
    } else {
        String::new()
    };
    let hint = if !admin_view && !account_url.is_empty() {
        let link = cat!(r#"<a href="/auth/refresh"#, esc(&login_query(return_to)), r#"">"#, esc(&t.s("refreshLink")), "</a>");
        cat!(r#"<p class="muted small">"#, fill(&t.s("refreshHint"), &[("link", &link)]), "</p>")
    } else {
        String::new()
    };
    cat!(
        "<section class=\"panel mail-panel\">\n        <h2>", when(admin_view, "[ADMIN] "), esc(&t.s("mailWidgetTitle")), r#"</h2>
        <div class="mail-row">
            <form method="post" action=""#, esc(action), r#"" class="mail-form" data-api=""#, esc(api_url), r#"" data-error-label=""#, esc(&t.s("mailSaveFailed")), r#"">
                <input type="hidden" name="return" value=""#, esc(return_to), r#"">
                <label class="toggle"><input type="checkbox" name="enabled" value="1""#, when(user.email_notifications != 0, " checked"), ">\n                    <span>",
        fill(&t.s("mailToggle"), &[("email", &cat!("<strong>", esc(&email), "</strong>"))]),
        "</span></label>\n                <noscript><button type=\"submit\" class=\"secondary\">", esc(&t.s("save")),
        "</button></noscript>\n            </form>\n            ", change, "\n        </div>\n        ", hint, "\n    </section>"
    )
}

fn person_chip(p: &Person) -> String {
    cat!(r#"<a class="person-chip" href="/u/"#, esc(&encode_uri_component(&p.username)), r#"">"#, avatar(&p.username, "small"), "<span>", esc(&p.username), "</span></a>")
}

pub fn profile_page(ctx: &Ctx, profile: &Profile, games: &[Game], o: &ProfileOpts) -> String {
    let t = &ctx.t;
    let path = cat!("/u/", encode_uri_component(&profile.username));
    let name = profile.username.as_str();
    let with_shared: Vec<(&Person, Vec<&Game>)> = o.shared.iter().map(|e| (&e.person, upcoming_games(&e.games))).filter(|(_, g)| !g.is_empty()).collect();
    let upcoming = upcoming_games(games);
    let released = released_games(games);
    let released_refs: Vec<&Game> = released.iter().collect();
    let shared_section = if o.own && !o.following.is_empty() {
        let inner = if with_shared.is_empty() {
            cat!(r#"<p class="empty">"#, esc(&t.s("noSharedGames")), "</p>")
        } else {
            join(&with_shared, |(person, both)| {
                cat!(
                    r#"<div class="day"><h3><a class="person-heading" href="/u/"#, esc(&encode_uri_component(&person.username)), r#"">"#, avatar(&person.username, "small"), "<span>", esc(&person.username),
                    r#"</span></a><small class="count">"#, esc(&t.t("gameCount", &[A::I(both.len() as i64)])), "</small></h3>",
                    games_view(both, ctx, "profile", GridOpts { show_day: true, page_key: cat!("friend-", person.username), ..GridOpts::default() }), "</div>"
                )
            })
        };
        cat!(r#"<section class="profile-section"><h2>"#, esc(&t.s("followedByFriends")), view_toggle(ctx, "profile"), "</h2>\n            ", inner, "\n        </section>")
    } else if !o.own && !with_shared.is_empty() {
        cat!(
            r#"<section class="profile-section"><h2>"#, esc(&t.t("followedByYouAnd", &[A::S(name)])), view_toggle(ctx, "profile"), "</h2>",
            games_view(&with_shared[0].1, ctx, "profile", GridOpts { show_day: true, page_key: "shared".into(), ..GridOpts::default() }), "</section>"
        )
    } else {
        String::new()
    };
    let followers: &[Person] = o.followers.as_deref().unwrap_or(&[]);
    let has_followers = !followers.is_empty();
    let mut follower_text = esc(&t.t("followerCount", &[A::I(profile.follower_count)]));
    if has_followers {
        follower_text = cat!(r#"<button type="button" class="linkish follower-link" data-open-dialog="followers-dialog">"#, follower_text, "</button>");
    }
    let followers_dialog = if has_followers {
        cat!(
            r#"<dialog id="followers-dialog" class="modal" aria-labelledby="followers-title">
            <button type="button" class="modal-close" data-close-dialog aria-label=""#, esc(&t.s("close")), r#"">×</button>
            <h2 id="followers-title">"#, esc(&t.t("followersOf", &[A::S(name)])), "</h2>\n            <div class=\"follower-list\">", join(followers, person_chip), "</div>\n        </dialog>"
        )
    } else {
        String::new()
    };
    let own_section = if o.own {
        let ics = esc(&o.ics_url);
        cat!(
            r#"<section class="calendar-links" aria-label=""#, esc(&t.s("calendarSubscription")), r#"">
            <a class="button" href=""#, esc(&o.google_calendar_url), r#"" target="_blank" rel="noopener noreferrer">"#, ICON_CALENDAR, "<span>", esc(&t.s("subscribeGoogle")), r#"</span></a>
            <button type="button" class="secondary" data-copy-value=""#, ics, r#"" data-copied-label=""#, esc(&t.s("calendarLinkCopied")), r#"" data-failed-label=""#, esc(&t.s("copyFailed")), r#"" title=""#, esc(&t.s("copyIcalHint")), r#"">"#, ICON_LINK, "<span>", esc(&t.s("copyIcal")), r#"</span></button>
            <button type="button" class="secondary" data-open-dialog="regen-dialog">"#, ICON_REFRESH, "<span>", esc(&t.s("newAddress")), r#"</span></button>
            <span class="copied" role="status" aria-live="polite"></span>
        </section>
        <dialog id="regen-dialog" class="modal" aria-labelledby="regen-title">
            <h2 id="regen-title">"#, esc(&t.s("newAddressTitle")), "</h2>\n            <p>", emphasize(&t.s("newAddressWarning")), "</p>\n            <p>", esc(&t.s("newAddressGoogle")), "</p>\n            <p>", esc(&t.s("newAddressNote")), r#"</p>
            <form method="post" action="/reminders/ics/regenerate" class="modal-actions">
                <button type="button" class="secondary" data-close-dialog>"#, esc(&t.s("cancel")), "</button>\n                <button type=\"submit\" class=\"danger\">", esc(&t.s("newAddressConfirm")), "</button>\n            </form>\n        </dialog>"
        )
    } else {
        String::new()
    };
    let mail = match &o.mail_user {
        Some(u) => mail_panel(
            ctx,
            u,
            &cat!(path, "/notifications"),
            &cat!("/api/users/", encode_uri_component(&profile.username), "/notifications"),
            &path,
            &o.account_url,
            !o.own,
            &o.admin_url,
        ),
        None => String::new(),
    };
    let following_section = if o.following.is_empty() {
        String::new()
    } else {
        cat!(r#"<section class="following"><h2>"#, esc(&t.s(if o.own { "followsOwn" } else { "followsOther" })), r#"</h2><div class="chips">"#, join(&o.following, person_chip), "</div></section>")
    };
    let tracked_body = if !upcoming.is_empty() {
        games_view(&upcoming, ctx, "profile", GridOpts { show_day: true, page_key: "tracked".into(), ..GridOpts::default() })
    } else {
        let text = if games.is_empty() && o.own { fill(&t.s("noGamesOwn"), &[("bell", ICON_BELL)]) } else { esc(&t.s(if released.is_empty() { "noGamesOther" } else { "noUpcomingGames" })) };
        cat!(r#"<p class="empty">"#, text, "</p>")
    };
    let released_section = if released.is_empty() {
        String::new()
    } else {
        cat!(
            r#"<section class="profile-section"><h2>"#, esc(&t.s("releasedGames")), view_toggle(ctx, "profile"), r#"<small class="count">"#, esc(&t.t("gameCount", &[A::I(released.len() as i64)])), "</small></h2>\n            ",
            games_view(&released_refs, ctx, "profile", GridOpts { show_day: true, descending: true, page_key: "released".into(), ..GridOpts::default() }), "\n        </section>"
        )
    };
    let callout = if o.calendar_regenerated {
        let ics = esc(&o.ics_url);
        cat!(
            "<p class=\"callout success\" data-clear-query>\n            ", ICON_CHECK, "<span>", esc(&t.s("newAddressDone")), r#" <a href=""#, ics, r#"" data-copy-value=""#, ics,
            r#"" data-copied-label=""#, esc(&t.s("calendarLinkCopied")), r#"" data-failed-label=""#, esc(&t.s("copyFailed")), r#"">"#, esc(&t.s("copyNewUrl")),
            "</a> <span class=\"copied\" role=\"status\" aria-live=\"polite\"></span></span>\n        </p>"
        )
    } else {
        String::new()
    };
    let content = cat!(
        callout, "\n        <section class=\"profile-head\">\n            ", avatar(&profile.username, "large"), "\n            <div class=\"profile-title\">\n                <h1>", esc(name),
        "</h1>\n                <p class=\"muted\">", follower_text, " · ", esc(&t.t("followingCount", &[A::I(profile.following_count)])), "</p>\n            </div>\n            ",
        follow_button(profile.id, &profile.username, profile.followed != 0, ctx, &path), "\n        </section>\n        ", followers_dialog, "\n        ", own_section,
        "\n        ", mail, "\n        ", following_section, "\n        ", shared_section, "\n        <section class=\"profile-section\"><h2>",
        esc(&if o.own { t.s("followedByYou") } else { t.t("followedBy", &[A::S(name)]) }), view_toggle(ctx, "profile"), r#"<small class="count">"#,
        esc(&t.t("gameCount", &[A::I(upcoming.len() as i64)])), "</small></h2>\n            ", tracked_body, "\n        </section>\n        ", released_section
    );
    layout(ctx, &content)
}

// Events -----------------------------------------------------------------------------------

fn event_when(e: &Event, t: &Translator) -> String {
    match e.start_time {
        None => t.s("dateTba"),
        Some(start) => t.event_span(start, e.end_time.unwrap_or(0)),
    }
}

fn days_until(start: i64, now: i64) -> i64 {
    (day_unix(&day_in_berlin(start)) - day_unix(&day_in_berlin(now))) / 86400
}

fn state_chip(state: &str, t: &Translator, e: &Event, now: i64) -> String {
    match state {
        "live" => cat!(r#"<span class="chip live">"#, ICON_LIVE, esc(&t.s("liveNow")), "</span>"),
        "upcoming" => cat!(r#"<span class="chip upcoming">"#, esc(&t.t("startsIn", &[A::I(days_until(e.start_time.unwrap(), now))])), "</span>"),
        _ => String::new(),
    }
}

pub fn events_page(ctx: &Ctx, events: &[&Event], now: i64, configured: bool, synced: bool, show_older: bool, older_count: usize) -> String {
    let t = &ctx.t;
    let mut rows = String::new();
    let mut month: Option<String> = None;
    for e in events {
        let label = match e.start_time {
            Some(start) => t.month_year_berlin(start),
            None => t.s("dateTba"),
        };
        if month.as_deref() != Some(label.as_str()) {
            rows.push_str(&cat!(r#"<h2 class="event-month">"#, esc(&label), "</h2>"));
            month = Some(label);
        }
        let logo = if e.logo.is_empty() { ICON_TROPHY.to_string() } else { cat!(r#"<img src=""#, esc(&cover_url(&e.logo, "t_logo_med")), r#"" alt="" loading="lazy">"#) };
        rows.push_str(&cat!(
            r#"<a class="event-tile" href="/events/"#, esc(&encode_uri_component(&e.slug)), "\">\n            <span class=\"event-logo\">", logo,
            "</span>\n            <span class=\"event-info\">\n                <span class=\"event-name\"><strong>", esc(&e.name), "</strong><small>",
            esc(&t.t("gameCount", &[A::I(e.game_count)])), "</small></span>\n                <span class=\"event-time\">", esc(&event_when(e, t)),
            "</span>\n                <span class=\"event-badge\">", state_chip(event_state(e, now), t, e, now), "</span>\n            </span>\n        </a>"
        ));
    }
    let toggle = if show_older {
        cat!(r#"<a class="more older-toggle" href="/events">"#, esc(&t.s("hideOlderEvents")), "</a>")
    } else if older_count > 0 {
        cat!(r#"<a class="more older-toggle" href="/events?older=1">"#, esc(&t.t("showOlderEvents", &[A::I(older_count as i64)])), "</a>")
    } else {
        String::new()
    };
    let body = if !events.is_empty() {
        cat!(r#"<section class="events">"#, rows, "</section>")
    } else {
        let key = if !configured { "noEventsConfigured" } else if synced { "noEvents" } else { "firstEventSync" };
        cat!(r#"<p class="empty">"#, esc(&t.s(key)), "</p>")
    };
    layout(ctx, &cat!(toggle, body))
}

pub fn event_page(ctx: &Ctx, e: &Event, games: &[Game], now: i64) -> String {
    let t = &ctx.t;
    let state = event_state(e, now);
    let refs: Vec<&Game> = games.iter().collect();
    let body = if !games.is_empty() {
        cat!(
            r#"<section class="day"><h2><span>"#, esc(&t.s("shownInOrder")), "</span>", view_toggle(ctx, "discovery"), r#"<small class="count">"#,
            esc(&t.t("gameCount", &[A::I(games.len() as i64)])), "</small></h2>",
            games_view(&refs, ctx, "discovery", GridOpts { show_day: true, numbered: true, page_key: "event".into(), ..GridOpts::default() }), "</section>"
        )
    } else {
        cat!(r#"<p class="empty">"#, esc(&t.s(if state == "upcoming" { "noGamesAnnounced" } else { "igdbListsNone" })), "</p>")
    };
    let stream = if !e.live_stream_url.is_empty() && state != "past" {
        cat!(r#"<p><a class="more" href=""#, esc(&e.live_stream_url), r#"" target="_blank" rel="noopener">"#, ICON_PLAY, " ", esc(&t.s("watchStream")), "</a></p>")
    } else {
        String::new()
    };
    let content = cat!(
        r#"<section class="event-head""#, when(state == "live", r#" data-live-refresh="60""#), ">\n            ",
        if e.logo.is_empty() { String::new() } else { cat!(r#"<img class="event-logo-large" src=""#, esc(&cover_url(&e.logo, "t_logo_med")), r#"" alt="">"#) },
        "\n            <div>\n                <h1>", esc(&e.name), " ", state_chip(state, t, e, now), "</h1>\n                <p class=\"when\">", ICON_CALENDAR, "<span>", esc(&event_when(e, t)),
        "</span></p>\n                ", if state == "live" { cat!(r#"<p class="muted small">"#, esc(&t.s("liveHint")), "</p>") } else { String::new() },
        "\n                ", stream, "\n            </div>\n        </section>\n        ", body
    );
    layout(ctx, &content)
}

// Search, people, admin, messages, unsubscribe and the game modal --------------------------

pub fn search_page(ctx: &Ctx, results: &[Game], q: &str, error: &str) -> String {
    let t = &ctx.t;
    let refs: Vec<&Game> = results.iter().collect();
    let content = cat!(
        r#"
        <form class="search" method="get" action="/search">
            <input type="search" name="q" value=""#, esc(q), r#"" placeholder=""#, esc(&t.s("searchPlaceholder")), r#"" autofocus aria-label=""#, esc(&t.s("searchLabel")), r#"">
            <button type="submit">"#, ICON_SEARCH, "<span>", esc(&t.s("search")), "</span></button>\n        </form>\n        ",
        if error.is_empty() { String::new() } else { cat!(r#"<p class="flash">"#, esc(error), "</p>") }, "\n        ",
        if !q.is_empty() && results.is_empty() { cat!(r#"<p class="empty">"#, esc(&t.t("noGamesFor", &[A::S(q)])), "</p>") } else { String::new() }, "\n        ",
        if results.is_empty() { String::new() } else { grid(&refs, ctx, &GridOpts { show_day: true, ..GridOpts::default() }) }
    );
    layout(ctx, &content)
}

pub fn people_page(ctx: &Ctx, people: &[PersonRow]) -> String {
    let t = &ctx.t;
    let me = ctx.user.as_ref().map(|u| u.id).unwrap_or(0);
    let rows = join(people, |p| {
        cat!(
            "<div class=\"person\">\n            <a class=\"person-link\" href=\"/u/", esc(&encode_uri_component(&p.username)), "\">", avatar(&p.username, ""),
            "\n                <span><strong>", esc(&p.username), "</strong><small>", esc(&t.t("gameCount", &[A::I(p.reminder_count)])), " · ",
            esc(&t.t("followerCount", &[A::I(p.follower_count)])), "</small></span></a>\n            ",
            if p.id == me { cat!(r#"<span class="you">"#, esc(&t.s("you")), "</span>") } else { follow_button(p.id, &p.username, p.followed != 0, ctx, "/people") },
            "\n        </div>"
        )
    });
    layout(ctx, &cat!("<section class=\"people\">\n        ", rows, "\n    </section>"))
}

/// JS truthiness of a JSON value
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// String(value) as a template literal shows it
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number(n),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

fn js_number(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    let f = n.as_f64().unwrap_or(0.0);
    if f.fract() == 0.0 && f.abs() < 1e21 { format!("{f:.0}") } else { f.to_string() }
}

/// How html`` renders an interpolated value: null/undefined/false as nothing, the rest escaped
fn render(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        _ => esc(&js_string(v)),
    }
}

/// `value || fallback` interpolated
fn or_text(v: &Value, fallback: &str) -> String {
    if truthy(v) { esc(&js_string(v)) } else { esc(fallback) }
}

/// n.toLocaleString('en-US'); null/undefined -> '?'
fn locale_number(v: &Value) -> String {
    let Some(f) = v.as_f64() else {
        return if v.is_null() { "?".into() } else { js_string(v) };
    };
    let negative = f < 0.0;
    let rounded = (f.abs() * 1000.0).round() / 1000.0;
    let int = rounded.trunc() as u64;
    let mut frac = format!("{:.3}", rounded.fract());
    frac = frac.trim_start_matches('0').trim_end_matches('0').to_string();
    if frac == "." {
        frac.clear();
    }
    let digits = int.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    cat!(if negative && (int != 0 || !frac.is_empty()) { "-" } else { "" }, grouped, frac)
}

fn progress_bar(value: &Value, max: &Value, label: &str) -> String {
    if !truthy(max) {
        return String::new();
    }
    cat!(r#"<progress max=""#, render(max), r#"" value=""#, render(value), r#"" aria-label=""#, esc(label), r#""></progress>"#)
}

const SPINNER: &str = r#"<span aria-label="Running" class="spinner"></span>"#;

pub fn admin_status_fragment(status: &Value) -> String {
    let null = Value::Null;
    let sync = &status["sync"];
    let events = &status["events"];
    let counts = &status["counts"];
    let p = &sync["progress"];
    let has_p = truthy(p);
    let sync_line = if !truthy(&sync["configured"]) {
        "IGDB is not configured (TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET)".to_string()
    } else if has_p {
        let phase = js_string(&p["phase"]);
        let name = match phase.as_str() {
            "window" => "Fetching games releasing in the sync window",
            "saving" => "Saving games",
            "tracked" => "Refreshing tracked games",
            _ => "",
        };
        cat!(
            if name.is_empty() { phase.clone() } else { name.to_string() },
            if phase == "window" { cat!(": ", locale_number(&p["fetched"]), " of ", locale_number(&p["total"]), " games") } else { String::new() }
        )
    } else {
        "Idle".to_string()
    };
    let ep = &events["progress"];
    let event_line = if !truthy(&events["configured"]) {
        "IGDB is not configured".to_string()
    } else if truthy(&events["running"]) {
        if truthy(ep) { cat!("Syncing showcases: ", js_string(&ep["done"]), " of ", js_string(&ep["total"])) } else { "Fetching the event list".to_string() }
    } else {
        "Idle".to_string()
    };
    let up = status["uptimeSeconds"].as_f64().unwrap_or(0.0);
    let uptime = format!("{}d {}h {}m", (up / 86400.0).floor(), (up % 86400.0 / 3600.0).floor(), (up % 3600.0 / 60.0).floor());
    let started = if has_p && truthy(&p["startedAt"]) { cat!(" (started ", js_string(&p["startedAt"]), ")") } else { String::new() };
    let last_result = &sync["lastResult"];
    let result_text = if truthy(last_result) {
        cat!(" · ", locale_number(&last_result["games"]), " games in window, ", locale_number(&last_result["tracked"]), " tracked refreshed")
    } else {
        String::new()
    };
    let error = &sync["lastError"];
    let running = truthy(&sync["running"]) || truthy(&events["running"]);
    let count = |key: &str| locale_number(counts.get(key).unwrap_or(&null));
    cat!(
        r#"<section class="panel admin-panel" data-running=""#, if running { "1" } else { "0" }, "\">\n            <h2>[ADMIN] IGDB release sync ",
        when(truthy(&sync["running"]), SPINNER), "</h2>\n            <p role=\"status\">", esc(&sync_line), esc(&started), "</p>\n            ",
        if has_p && p["phase"] == "window" { progress_bar(&p["fetched"], &p["total"], "Games fetched") } else { String::new() },
        "\n            <p>Last completed: ", or_text(&sync["lastSync"], "Never"), esc(&result_text), "</p>\n            ",
        if truthy(&sync["nextRun"]) { cat!("<p>Next sync: ", render(&sync["nextRun"]), "</p>") } else { String::new() }, "\n            ",
        if truthy(error) { cat!(r#"<p class="admin-error" role="alert">Last run failed at "#, render(&error["at"]), ": ", render(&error["message"]), "</p>") } else { String::new() },
        "\n        </section>\n        <section class=\"panel admin-panel\">\n            <h2>[ADMIN] Showcase events ", when(truthy(&events["running"]), SPINNER),
        "</h2>\n            <p role=\"status\">", esc(&event_line), "</p>\n            ",
        if truthy(ep) { progress_bar(&ep["done"], &ep["total"], "Events synced") } else { String::new() },
        "\n            <p>Last completed: ", or_text(&events["lastSync"], "Never"), r#"</p>
        </section>
        <section class="panel admin-panel">
            <h2>[ADMIN] System</h2>
            <dl class="admin-counts">
                <dt>Games</dt><dd>"#, count("games"), "</dd>\n                <dt>Release dates</dt><dd>", count("releases"),
        "</dd>\n                <dt>With popularity</dt><dd>", count("popularity"), "</dd>\n                <dt>Cached details</dt><dd>", count("details"),
        "</dd>\n                <dt>Events</dt><dd>", count("events"), "</dd>\n                <dt>Users</dt><dd>", count("users"),
        "</dd>\n                <dt>Active sessions</dt><dd>", count("sessions"), "</dd>\n                <dt>Reminders</dt><dd>", count("reminders"),
        "</dd>\n                <dt>Follows</dt><dd>", count("follows"), "</dd>\n                <dt>IGDB</dt><dd>",
        if truthy(&sync["configured"]) { "Configured" } else { "Not configured" }, "</dd>\n                <dt>SSO</dt><dd>",
        if truthy(&status["sso"]) { "Configured" } else { "Not configured" }, "</dd>\n                <dt>Uptime</dt><dd>", esc(&uptime),
        "</dd>\n            </dl>\n        </section>"
    )
}

fn popscore_panel(popscore: &Value) -> String {
    cat!(
        r#"<section class="panel" data-popscore>
        <h2>[ADMIN] IGDB popularity refresh <span data-popscore-busy hidden aria-label="Running" class="spinner"></span></h2>
        <p data-popscore-state role="status">Loading refresh status</p>
        <progress data-popscore-progress max="1" value="0" aria-label="Games refreshed"></progress>
        <p data-popscore-completed>Last completed: "#, or_text(&popscore["lastCompleted"], "Never"), r#"</p>
        <p data-popscore-next>Next refresh: "#, render(&popscore["nextRefresh"]), r#"</p>
        <p data-popscore-error role="alert"></p>
        <button type="button" data-popscore-start>Refresh all games</button>
        <button type="button" data-popscore-cancel hidden>Cancel refresh</button>
        <noscript><p>Enable JavaScript to view progress and control background refreshes.</p></noscript>
    </section>"#
    )
}

pub fn admin_page(ctx: &Ctx, status: &Value, popscore: Option<&Value>) -> String {
    let content = cat!(
        "\n        <div data-admin-status>", admin_status_fragment(status), "</div>\n        ",
        match popscore {
            Some(p) if truthy(p) => popscore_panel(p),
            _ => String::new(),
        }
    );
    layout(ctx, &content)
}

pub fn message_page(ctx: &Ctx, title: &str, message: &str, status: u16) -> String {
    let mut ctx = ctx.clone();
    ctx.title = title.to_string();
    let login = if status == 401 {
        cat!(r#"<p><a class="button" href="/login"#, esc(&login_query(&ctx.path)), r#"">"#, esc(&ctx.t.s("logIn")), "</a></p>")
    } else {
        String::new()
    };
    let content = cat!(r#"<section class="panel"><h2>"#, esc(title), "</h2><p>", esc(message), "</p>", login, "</section>");
    layout(&ctx, &content)
}

fn mask_email(email: &str) -> String {
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    // String.slice(0, 1) takes one UTF-16 unit; outside the BMP that is half a character
    let first: String = match local.chars().next() {
        Some(c) if (c as u32) > 0xffff => "\u{fffd}".into(),
        Some(c) => c.to_string(),
        None => String::new(),
    };
    cat!(first, "•••@", domain)
}

pub fn unsubscribe_page(ctx: &Ctx, user: &User, action: &str, done: bool) -> String {
    let t = &ctx.t;
    let masked = mask_email(&user.email);
    let content = if done {
        cat!(
            r#"<section class="panel"><h2>"#, esc(&t.s("unsubscribedTitle")), "</h2>\n            <p>", esc(&t.t("unsubscribedText", &[A::S(&masked)])),
            "</p>\n            <p><a class=\"button secondary\" href=\"/reminders\">", esc(&t.s("turnMailsBackOn")), "</a></p></section>"
        )
    } else {
        cat!(
            r#"<section class="panel"><h2>"#, esc(&t.s("unsubscribeTitle")), "</h2>\n            <p>",
            esc(&t.s(if user.email_notifications == 0 { "alreadyOff" } else { "stopMailsFor" })), " <strong>", esc(&masked),
            "</strong>.</p>\n            <form method=\"post\" action=\"", esc(action), "\"><button type=\"submit\">", esc(&t.s("unsubscribe")), "</button></form></section>"
        )
    };
    layout(ctx, &content)
}

struct Media {
    kind: &'static str,
    id: String,
    label: String,
    thumb: String,
    full: Option<String>,
}

fn game_links(links: &[crate::feeds::Link], t: &Translator) -> String {
    if links.is_empty() {
        return String::new();
    }
    let label = |l: &crate::feeds::Link| if l.label.is_empty() { t.s(if l.kind == "press" { "pressKit" } else { "officialWebsite" }) } else { l.label.clone() };
    let row = |group: &str, title: String| {
        let entries: Vec<&crate::feeds::Link> = links.iter().filter(|l| l.group == group).collect();
        if entries.is_empty() {
            return String::new();
        }
        cat!(
            r#"<div class="link-row"><span class="link-row-title">"#, esc(&title), "</span>",
            join(&entries, |l| cat!(r#"<a class="game-link link-"#, esc(&l.kind), r#"" href=""#, esc(&l.url), r#"" target="_blank" rel="noopener noreferrer">"#, esc(&label(l)), "</a>")),
            "</div>"
        )
    };
    cat!(
        r#"<section class="game-links" aria-label=""#, esc(&t.s("links")), r#"">"#, row("store", t.s("linksStores")), row("community", t.s("linksCommunity")),
        row("other", t.s("linksOther")), "</section>"
    )
}

pub fn game_detail_fragment(ctx: &Ctx, game: &Game, details: Option<&Value>) -> String {
    let t = &ctx.t;
    let details = details.filter(|d| truthy(d));
    let null = Value::Null;
    let field = |key: &str| details.and_then(|d| d.get(key)).unwrap_or(&null);
    let cover = cover_url(&game.cover, "t_cover_big");
    let tentative = !game.day.is_empty() && is_estimate(game);
    let when_text = if game.day.is_empty() {
        t.s("noDateYet")
    } else if tentative {
        t.estimate_label(&game.precision, &game.day, true)
    } else {
        t.long_date(&game.day)
    };
    let mut media: Vec<Media> = Vec::new();
    if let Some(videos) = field("videos").as_array() {
        for v in videos {
            let id = render_raw(&v["videoId"]);
            let label = if truthy(&v["name"]) { js_string(&v["name"]) } else { t.s("trailer") };
            media.push(Media { kind: "video", thumb: cat!("/yt/", id, ".jpg"), id, label, full: None });
        }
    }
    if let Some(images) = field("images").as_array() {
        for image in images {
            let id = render_raw(image);
            let url = |size: &str| if id.starts_with("https:") || id.starts_with("data:image/") { id.clone() } else { cover_url(&id, size) };
            media.push(Media { kind: "image", label: t.s("screenshot"), thumb: url("t_screenshot_med"), full: Some(url("t_1080p")), id: id.clone() });
        }
    }
    let stage = |m: &Media| {
        if m.kind == "video" {
            cat!(
                r#"<button type="button" class="media-poster" data-video=""#, esc(&m.id), r#"" aria-label=""#, esc(&t.t("playTrailer", &[A::S(&m.label)])),
                r#""><img src=""#, esc(&m.thumb), r#"" alt=""><span class="play-overlay">"#, ICON_PLAY, "</span></button>"
            )
        } else {
            cat!(r#"<img src=""#, esc(m.full.as_deref().unwrap_or("")), r#"" alt=""#, esc(&m.label), r#"">"#)
        }
    };
    let websites: Vec<String> = field("websites").as_array().map(|a| a.iter().filter_map(|w| w.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let summary = field("summary");
    let media_html = if media.is_empty() {
        cat!(r#"<p class="empty">"#, esc(&t.s(if details.is_some() { "noMedia" } else { "detailsUnavailable" })), "</p>")
    } else {
        let steps = if media.len() > 1 {
            cat!(
                r#"<button type="button" class="media-step previous" data-media-step="-1" aria-label=""#, esc(&t.s("previousMedia")),
                r#"">←</button><button type="button" class="media-step next" data-media-step="1" aria-label=""#, esc(&t.s("nextMedia")), r#"">→</button>"#
            )
        } else {
            String::new()
        };
        let strip = if media.len() > 1 {
            let mut thumbs = String::new();
            for (i, m) in media.iter().enumerate() {
                thumbs.push_str(&cat!(
                    r#"<button type="button" class="media-thumb"#, when(i == 0, " active"), r#"" data-media-kind=""#, m.kind, r#"" data-media-id=""#, esc(&m.id),
                    r#"" data-media-full=""#, esc(m.full.as_deref().unwrap_or("")), r#"" data-media-thumb=""#, esc(&m.thumb), r#"" aria-label=""#, esc(&m.label),
                    "\">\n            <img src=\"", esc(&m.thumb), r#"" alt="" loading="lazy">"#,
                    if m.kind == "video" { cat!(r#"<span class="play-overlay small">"#, ICON_PLAY, "</span>") } else { String::new() }, "</button>"
                ));
            }
            cat!(
                r#"<div class="media-strip-wrap"><div class="media-strip">"#, thumbs, "</div>\n            ",
                r#"<button type="button" class="strip-scroll previous" data-strip-scroll="-1" aria-label=""#, esc(&t.s("scrollBack")), r#"" title=""#, esc(&t.s("scrollBack")),
                r#"" hidden>‹</button><button type="button" class="strip-scroll next" data-strip-scroll="1" aria-label=""#, esc(&t.s("scrollForward")), r#"" title=""#,
                esc(&t.s("scrollForward")), r#"" hidden>›</button></div>"#
            )
        } else {
            String::new()
        };
        cat!(
            "<div class=\"media-carousel\">\n            <div class=\"media-stage\" data-media-stage>", stage(&media[0]), "</div>\n            ", steps,
            "\n        </div>\n        ", strip
        )
    };
    cat!(
        r#"<button type="button" class="modal-close" data-close-dialog aria-label=""#, esc(&t.s("close")), r#"">×</button>
    <article class="game-detail">
        <header class="game-detail-head">
            "#,
        if cover.is_empty() {
            cat!(r#"<span class="game-detail-cover placeholder">"#, ICON_PAD, "</span>")
        } else {
            cat!(r#"<img class="game-detail-cover" src=""#, esc(&cover), r#"" alt=""#, esc(&t.t("cover", &[A::S(&game.name)])), r#"">"#)
        },
        "\n            <div class=\"game-detail-meta\">\n                <h2>", esc(&game.name), "</h2>\n                <p class=\"when", when(tentative, " est"), "\">", ICON_CALENDAR,
        "<span>", esc(&when_text), "</span></p>\n                <p class=\"platforms\">", ICON_PAD, "<span>", platform_list(game, t),
        "</span></p>\n                <div class=\"actions\">", bell(game, ctx), friend_avatars(game, ctx),
        if game.url.is_empty() {
            String::new()
        } else {
            cat!(r#"<a class="igdb-link" href=""#, esc(&game.url), r#"" target="_blank" rel="noopener">"#, esc(&t.s("viewOnIgdb")), "</a>")
        },
        "</div>\n            </div>\n        </header>\n        ",
        if truthy(summary) { cat!(r#"<p class="game-detail-summary">"#, render(summary), "</p>") } else { String::new() }, "\n        ",
        game_links(&crate::feeds::classify_links(&websites), t), "\n        ", media_html, "\n    </article>"
    )
}

/// An interpolated value before escaping (null/false as "")
fn render_raw(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        _ => js_string(v),
    }
}
