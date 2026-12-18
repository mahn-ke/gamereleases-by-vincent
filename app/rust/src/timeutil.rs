// time.js: ISO day strings (YYYY-MM-DD), Europe/Berlin conversions and estimate labels

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike};
use chrono_tz::Europe::Berlin;

pub fn parse_day(day: &str) -> NaiveDate {
    NaiveDate::from_ymd_opt(atoi(&day[0..4]) as i32, atoi(&day[5..7]) as u32, atoi(&day[8..10]) as u32).expect("valid day")
}

pub fn atoi(s: &str) -> i64 {
    s.bytes().fold(0, |n, c| n * 10 + (c - b'0') as i64)
}

pub fn format_day(d: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

pub fn add_days(day: &str, count: i64) -> String {
    format_day(parse_day(day) + Duration::days(count))
}

pub fn day_unix(day: &str) -> i64 {
    parse_day(day).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
}

pub fn berlin(unix: i64) -> DateTime<chrono_tz::Tz> {
    Berlin.timestamp_opt(unix, 0).unwrap()
}

pub fn day_in_berlin(unix: i64) -> String {
    format_day(berlin(unix).date_naive())
}

pub fn hour_minute(unix: i64) -> String {
    let t = berlin(unix);
    format!("{}:{:02}", t.hour(), t.minute())
}

/// isDay: YYYY-MM-DD that round-trips through a UTC date
pub fn is_day(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    if b.iter().enumerate().any(|(i, c)| i != 4 && i != 7 && !c.is_ascii_digit()) {
        return false;
    }
    NaiveDate::from_ymd_opt(atoi(&value[0..4]) as i32, atoi(&value[5..7]) as u32, atoi(&value[8..10]) as u32).is_some()
}

pub const MONTHS_SHORT_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn last_day_of_month(year: i64, month: i64) -> String {
    let (y, m) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    format_day(NaiveDate::from_ymd_opt(y as i32, m as u32, 1).unwrap() - Duration::days(1))
}

pub fn ceil_div3(m: i64) -> i64 {
    (m + 2) / 3
}

pub fn estimate_label_en(precision: &str, day: &str, with_year: bool) -> String {
    let year = &day[0..4];
    let month = atoi(&day[5..7]);
    let suffix = if with_year { format!(" {year}") } else { String::new() };
    match precision {
        "month" => format!("Est. {}{}", MONTHS_SHORT_EN[(month - 1) as usize], suffix),
        "quarter" => format!("Est. Q{}{}", ceil_div3(month), suffix),
        "year" => format!("Est. {year}"),
        _ => String::new(),
    }
}

pub fn estimate_start(precision: &str, day: &str) -> String {
    let year = &day[0..4];
    let month = atoi(&day[5..7]);
    match precision {
        "month" => format!("{}-01", &day[0..7]),
        "quarter" => format!("{}-{:02}-01", year, (ceil_div3(month) - 1) * 3 + 1),
        "year" => format!("{year}-01-01"),
        _ => day.to_string(),
    }
}

pub fn ordinal_suffix(n: u32) -> &'static str {
    if n % 10 == 1 && n != 11 {
        "st"
    } else if n % 10 == 2 && n != 12 {
        "nd"
    } else if n % 10 == 3 && n != 13 {
        "rd"
    } else {
        "th"
    }
}

// Scheduling helpers of time.js (Europe/Berlin) ------------------------------------------------

fn berlin_local(day: &str, hour: u32) -> i64 {
    let local = parse_day(day).and_hms_opt(hour, 0, 0).unwrap();
    // Midnight and 07:00 are never inside a DST gap in Europe/Berlin
    Berlin.from_local_datetime(&local).earliest().unwrap().timestamp_millis()
}

/// startOfDayInZone(): the instant (ms) at which `day` starts in Berlin
pub fn start_of_day_berlin(day: &str) -> i64 {
    berlin_local(day, 0)
}

/// nextMidnightInZone(now) in ms
pub fn next_midnight_berlin(now_ms: i64) -> i64 {
    start_of_day_berlin(&add_days(&day_in_berlin(now_ms.div_euclid(1000)), 1))
}

/// dailyRefreshTimes(): (latest, next) 07:00 Berlin around `now_ms`
pub fn daily_refresh_times(now_ms: i64) -> (i64, i64) {
    let day = day_in_berlin(now_ms.div_euclid(1000));
    let today = berlin_local(&day, 7);
    if now_ms >= today { (today, berlin_local(&add_days(&day, 1), 7)) } else { (berlin_local(&add_days(&day, -1), 7), today) }
}

/// timestampInZone(): "2026/11/10 13:00:00 Europe/Berlin" for an ISO timestamp, None for none
pub fn timestamp_in_berlin(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    let ms = crate::clock::parse_iso(value)?;
    let t = Berlin.timestamp_millis_opt(ms).unwrap();
    Some(format!("{:04}/{:02}/{:02} {:02}:{:02}:{:02} Europe/Berlin", t.year(), t.month(), t.day(), t.hour(), t.minute(), t.second()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::iso;

    fn ms(value: &str) -> i64 {
        crate::clock::parse_iso(value).unwrap()
    }

    #[test]
    fn berlin_day_boundaries_in_winter_and_summer_time() {
        assert_eq!(day_in_berlin(ms("2026-11-13T22:59:59Z") / 1000), "2026-11-13");
        assert_eq!(day_in_berlin(ms("2026-11-13T23:00:00Z") / 1000), "2026-11-14");
        assert_eq!(day_in_berlin(ms("2026-07-13T21:59:59Z") / 1000), "2026-07-13");
        assert_eq!(day_in_berlin(ms("2026-07-13T22:00:00Z") / 1000), "2026-07-14");
    }

    #[test]
    fn next_berlin_midnight_is_exact_including_around_dst_switches() {
        assert_eq!(iso(next_midnight_berlin(ms("2026-11-13T12:00:00Z"))), "2026-11-13T23:00:00.000Z");
        assert_eq!(iso(next_midnight_berlin(ms("2026-07-13T12:00:00Z"))), "2026-07-13T22:00:00.000Z");
        assert_eq!(iso(next_midnight_berlin(ms("2026-03-28T12:00:00Z"))), "2026-03-28T23:00:00.000Z");
        assert_eq!(iso(next_midnight_berlin(ms("2026-03-29T12:00:00Z"))), "2026-03-29T22:00:00.000Z");
        assert_eq!(iso(next_midnight_berlin(ms("2026-10-24T12:00:00Z"))), "2026-10-24T22:00:00.000Z");
        assert_eq!(iso(next_midnight_berlin(ms("2026-10-25T12:00:00Z"))), "2026-10-25T23:00:00.000Z");
    }

    #[test]
    fn day_helpers() {
        assert_eq!(add_days("2026-12-31", 1), "2027-01-01");
        assert_eq!(add_days("2028-03-01", -1), "2028-02-29");
        assert!(is_day("2026-02-28"));
        assert!(!is_day("2026-02-30"));
        assert!(!is_day("2026-2-28"));
        assert!(!is_day("abcd-ef-gh"));
        assert_eq!(day_unix("2026-11-14"), 1794614400);
    }

    #[test]
    fn estimates_start_on_the_first_day_of_their_period() {
        assert_eq!(estimate_start("month", "2026-11-30"), "2026-11-01");
        assert_eq!(estimate_start("quarter", "2026-12-31"), "2026-10-01");
        assert_eq!(estimate_start("quarter", "2027-03-31"), "2027-01-01");
        assert_eq!(estimate_start("year", "2026-12-31"), "2026-01-01");
        assert_eq!(estimate_start("day", "2026-11-14"), "2026-11-14");
    }

    #[test]
    fn daily_schedule_remains_at_seven_berlin_across_both_dst_transitions() {
        let at = |now: &str| {
            let (latest, next) = daily_refresh_times(ms(now));
            (iso(latest), iso(next))
        };
        assert_eq!(at("2026-03-28T12:00:00Z"), ("2026-03-28T06:00:00.000Z".into(), "2026-03-29T05:00:00.000Z".into()));
        assert_eq!(at("2026-03-29T04:59:59Z"), ("2026-03-28T06:00:00.000Z".into(), "2026-03-29T05:00:00.000Z".into()));
        assert_eq!(at("2026-10-25T05:59:59Z"), ("2026-10-24T05:00:00.000Z".into(), "2026-10-25T06:00:00.000Z".into()));
        assert_eq!(at("2026-10-25T06:00:00Z"), ("2026-10-25T06:00:00.000Z".into(), "2026-10-26T06:00:00.000Z".into()));
        assert_eq!(timestamp_in_berlin(Some("2026-11-10T12:00:00.000Z")).as_deref(), Some("2026/11/10 13:00:00 Europe/Berlin"));
        assert_eq!(timestamp_in_berlin(None), None);
    }
}
