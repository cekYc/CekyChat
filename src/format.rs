//! Times and sizes as people write them.

use crate::model::Timestamp;
use chrono::{DateTime, Datelike, Local, NaiveDate};

fn local(time: Timestamp) -> DateTime<Local> {
    DateTime::from_timestamp_millis(time).unwrap_or_default().with_timezone(&Local)
}

pub fn date(time: Timestamp) -> NaiveDate {
    local(time).date_naive()
}

/// Time of day, e.g. `14:05`.
pub fn clock(time: Timestamp) -> String {
    local(time).format("%H:%M").to_string()
}

/// Heading above the messages of a day.
pub fn day(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..7 => day.format("%A").to_string(),
        _ if day.year() == today.year() => day.format("%-d %B").to_string(),
        _ => day.format("%-d %B %Y").to_string(),
    }
}

/// Short form for the contact list.
pub fn recent(time: Timestamp, today: NaiveDate) -> String {
    let day = date(time);
    match (today - day).num_days() {
        ..=0 => clock(time),
        1 => "Yesterday".into(),
        2..7 => day.format("%a").to_string(),
        _ if day.year() == today.year() => day.format("%-d %b").to_string(),
        _ => day.format("%d.%m.%y").to_string(),
    }
}

pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 || value >= 99.95 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Cut a text to at most `max` characters.
pub fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Shorten a file name in the middle, so that the extension stays visible.
pub fn shorten_file_name(name: &str, max: usize) -> String {
    let count = name.chars().count();
    if count <= max {
        return name.to_owned();
    }
    let end = (max / 3).max(1);
    let start: String = name.chars().take(max - end - 1).collect();
    let rest: String = name.chars().skip(count - end).collect();
    format!("{start}…{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 12).unwrap();
        let ago = |days| day(today - chrono::Days::new(days), today);
        assert_eq!(ago(0), "Today");
        assert_eq!(ago(1), "Yesterday");
        assert_eq!(ago(3), "Monday");
        assert_eq!(ago(20), "20 February");
        assert_eq!(ago(100), "2 December 2025");
        // A sender whose clock is ahead by a day.
        assert_eq!(day(today + chrono::Days::new(1), today), "13 March");
    }

    #[test]
    fn sizes() {
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1.0 KB"),
            (300_000, "293 KB"),
            (1_048_576, "1.0 MB"),
            (5_368_709_120, "5.0 GB"),
        ] {
            assert_eq!(size(bytes), expected);
        }
    }

    #[test]
    fn long_names_keep_their_ends() {
        assert_eq!(shorten("kısa", 10), "kısa");
        assert_eq!(shorten("çok uzun bir isim", 9), "çok uzun…");
        let name = shorten_file_name("2026 yaz tatili fotoğrafları.zip", 20);
        assert_eq!(name.chars().count(), 20);
        assert!(name.ends_with(".zip"), "{name}");
    }
}
