// platforms.js, ranking.js, events.js and event-orders.js

use regex::Regex;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

use crate::db::{Event, Game};

// platforms.js -----------------------------------------------------------------------------

pub const COMMON_PLATFORMS: [&str; 9] = ["PC", "PlayStation 5", "Xbox Series X", "Switch", "Switch 2", "PlayStation 4", "Xbox One", "iOS", "Android"];

const EXCLUDED: [&str; 24] = [
    "ios", "android", "mac", "linux", "browser", "web browser", "steam vr", "steamvr",
    "meta quest 2", "meta quest 3", "psvr2", "playstation vr2", "playstation vr 2",
    "evercade", "visionos", "neogeomvs", "neo geo mvs", "neogeoaes", "neo geo aes",
    "zxs", "zx spectrum", "oculus quest", "handheld", "arduboy",
];

pub fn enabled_by_default(platform: &str) -> bool {
    !EXCLUDED.contains(&platform.to_lowercase().as_str())
}

/// Common platforms in their fixed order, the rest alphabetically (case-insensitive, like localeCompare for these names)
pub fn order_platforms(platforms: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out: Vec<String> = platforms.into_iter().filter(|p| seen.insert(p.clone())).collect();
    let rank = |p: &str| COMMON_PLATFORMS.iter().position(|c| *c == p).unwrap_or(COMMON_PLATFORMS.len());
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())).then_with(|| a.cmp(b)));
    out
}

// ranking.js -------------------------------------------------------------------------------

pub const POPULARITY_SQL: &str = "(coalesce(pop.visits, 0) + coalesce(pop.want_to_play, 0)) * 0.5";
pub const HOTNESS_ORDER_SQL: &str = "g.hypes desc, popularity desc, reminder_count desc, g.name asc, g.id asc";
pub const PRECISION_RANK: &str = "case r.precision when 'day' then 0 when 'month' then 1 when 'quarter' then 2 else 3 end";

pub fn by_hotness(a: &Game, b: &Game) -> Ordering {
    b.hypes
        .cmp(&a.hypes)
        .then_with(|| b.popularity.partial_cmp(&a.popularity).unwrap_or(Ordering::Equal))
        .then_with(|| b.reminder_count.cmp(&a.reminder_count))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.id.cmp(&b.id))
}

// events.js --------------------------------------------------------------------------------

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

// \b in JS regexps is an ASCII word boundary
static NINTENDO: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)(?-u:\b)nintendo(?-u:\b)|(?-u:\b)pikmin(?-u:\b)|(?-u:\b)zelda(?-u:\b)|(?-u:\b)mario(?-u:\b)|(?-u:\b)pok[eé]mon(?-u:\b)|(?-u:\b)metroid(?-u:\b)|(?-u:\b)kirby(?-u:\b)|(?-u:\b)splatoon(?-u:\b)|(?-u:\b)animal crossing(?-u:\b)|(?-u:\b)fire emblem(?-u:\b)|(?-u:\b)xenoblade(?-u:\b)|(?-u:\b)smash bros(?-u:\b)|(?-u:\b)donkey kong(?-u:\b)")
});
static DIRECT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?-u:\b)direct(?-u:\b)"));
static FAN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(?-u:\b)modding(?-u:\b)|(?-u:\b)fan(?-u:\b)"));
static SHOWCASES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        re(r"(?i)^summer game fest(?-u:\b)"),
        re(r"(?i)^the game awards(?-u:\b)"),
        re(r"(?i)(?-u:\b)xbox(?-u:\b)"),
        re(r"(?i)(?-u:\b)playstation(?-u:\b)|(?-u:\b)state of play(?-u:\b)"),
        re(r"(?i)(?-u:\b)pc gaming show(?-u:\b)"),
        re(r"(?i)(?-u:\b)opening night live(?-u:\b)"),
    ]
});

pub fn is_showcase(name: &str) -> bool {
    SHOWCASES.iter().any(|r| r.is_match(name)) || (DIRECT.is_match(name) && NINTENDO.is_match(name) && !FAN.is_match(name))
}

fn roman(word: &str) -> Option<&'static str> {
    Some(match word {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        _ => return None,
    })
}

/// Comparable word list: case, accents, punctuation, "&" and roman numerals don't matter
pub fn name_tokens(name: &str) -> Vec<String> {
    let mut text = String::with_capacity(name.len());
    for c in name.nfkd() {
        if ('\u{300}'..='\u{36f}').contains(&c) || c == '\'' || c == '’' {
            continue;
        }
        if c == '&' {
            text.push_str(" and ");
            continue;
        }
        text.extend(c.to_lowercase());
    }
    text.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|w| !w.is_empty())
        .map(|w| roman(w).map(str::to_string).unwrap_or_else(|| w.to_string()))
        .collect()
}

#[derive(Clone, Debug)]
pub struct Video {
    pub id: i64,
    pub game_id: i64,
    pub video_id: Option<String>,
}

pub struct EventEntry {
    pub game_id: i64,
    pub video_id: Option<String>,
}

fn is_prefix(short: &[String], long: &[String]) -> bool {
    short.len() < long.len() && short.iter().zip(long).all(|(a, b)| a == b)
}

pub fn order_event_games(event_name: &str, game_ids: &[i64], videos: &[Video], names: &HashMap<i64, String>) -> Vec<EventEntry> {
    let curated: &[&[&str]] = if event_name == "The Game Awards 2026" { TGA_2026 } else { &[] };
    let mut trailer: HashMap<i64, Option<String>> = HashMap::new();
    let mut base: Vec<i64> = Vec::new();
    let mut sorted = videos.to_vec();
    sorted.sort_by_key(|v| v.id);
    for v in &sorted {
        trailer.entry(v.game_id).or_insert_with(|| v.video_id.clone());
        if !base.contains(&v.game_id) {
            base.push(v.game_id);
        }
    }
    for id in game_ids {
        if !base.contains(id) {
            base.push(*id);
        }
    }
    let mut ordered: Vec<i64> = Vec::new();
    if !curated.is_empty() {
        let candidates: Vec<(i64, Vec<String>)> = base.iter().filter_map(|id| names.get(id).map(|n| (*id, name_tokens(n)))).collect();
        let entries: Vec<Vec<Vec<String>>> = curated.iter().map(|list| list.iter().map(|s| name_tokens(s)).collect()).collect();
        let mut slots: Vec<Option<i64>> = vec![None; entries.len()];
        let mut taken: HashSet<i64> = HashSet::new();
        for (index, spellings) in entries.iter().enumerate() {
            if let Some((id, _)) = candidates.iter().find(|(id, tokens)| !taken.contains(id) && spellings.iter().any(|s| s == tokens)) {
                slots[index] = Some(*id);
                taken.insert(*id);
            }
        }
        for (index, spellings) in entries.iter().enumerate() {
            if slots[index].is_some() {
                continue;
            }
            let mut hits: Vec<&(i64, Vec<String>)> = candidates
                .iter()
                .filter(|(id, tokens)| !taken.contains(id) && spellings.iter().any(|s| is_prefix(s, tokens) || is_prefix(tokens, s)))
                .collect();
            hits.sort_by_key(|(_, tokens)| tokens.len());
            if let Some((id, _)) = hits.first() {
                slots[index] = Some(*id);
                taken.insert(*id);
            }
        }
        ordered.extend(slots.into_iter().flatten());
    }
    for id in &base {
        if !ordered.contains(id) {
            ordered.push(*id);
        }
    }
    ordered.into_iter().map(|game_id| EventEntry { game_id, video_id: trailer.get(&game_id).cloned().flatten() }).collect()
}

pub fn event_state(e: &Event, now: i64) -> &'static str {
    match (e.start_time, e.end_time) {
        (None, _) => "unscheduled",
        (Some(start), _) if now < start => "upcoming",
        (Some(_), Some(end)) if now <= end => "live",
        _ => "past",
    }
}

// event-orders.js --------------------------------------------------------------------------

static TGA_2026: &[&[&str]] = &[
        &["C2135"],
        &["Besiege Together"],
        &["Monster Hunter Wilds: Ascendance", "Monster Hunter Wilds"],
        &["Humankind II", "Humankind 2"],
        &["The Fall of Sil Myrrha"],
        &["Ovates of the Wheel"],
        &["Windblown"],
        &["Nautus"],
        &["TankRat"],
        &["Veera"],
        &["Street Fighter 6", "Street Fighter 6: Tifa Lockhart"],
        &["Tales of the Abyss Reprise", "Tales of the Abyss: Reprise"],
        &["BioShock: Memento Mori"],
        &["BioShock", "BioShock Remake"],
        &["The Witcher IV"],
        &["Dead Rising: Wreckoning"],
        &["Witchfire"],
        &["Turok: Origins"],
        &["Final Fantasy VII Revelation"],
        &["Kingdom Hearts IV"],
        &["Project Sanguis"],
        &["Codename: Rain"],
        &["Lufona: Lior's Nocturne"],
        &["Metro 2039"],
        &["007 First Light"],
        &["The Duskbloods"],
        &["The Cube", "Atomic Heart: The Cube"],
        &["The Lord of the Rings: Legolas", "Legolas"],
        &["Exodus"],
        &["Clutch"],
        &["Vindictus: Defying Fate"],
        &["God of War: Laufey"],
        &["Hitman: World of Assassination", "Hitman: The Standoff"],
        &["Resident Evil Requiem", "Resident Evil Requiem: Echoes of Spencer"],
        &["The Simpsons: Hit & Run", "The Simpsons: Hit & Run Remaster"],
        &["Tomb Raider: Legacy of Atlantis"],
        &["Lords of the Fallen II"],
        &["It Takes Another Two"],
        &["Lost Order"],
        &["Back 4 Blood 2"],
        &["Warrants: A Ready or Not Story"],
        &["Silver Palace"],
        &["Sword and Fairy: The Twin Blades"],
        &["Spyro: A Realm Beyond"],
        &["Sundown"],
        &["Until Dawn 2"],
        &["Nakwon: Last Paradise"],
        &["For the Stars"],
        &["Armored Core: Prisoner's Vigil"],
        &["Judas"],
        &["Cinder City"],
        &["Nekome: Nazi Hunter"],
        &["Resident Evil Code: Veronica", "Resident Evil Veronica"],
        &["Crossfire"],
        &["Dawnfire"],
        &["Injustice 3"],
        &["Star Wars: Knights of the Old Republic Remake", "Star Wars: Knights of the Old Republic"],
        &["Forza Horizon 6: Racers Paradise", "Forza Horizon 6"],
        &["Ace Attorney: Next Chapter"],
];
