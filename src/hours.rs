//! Bookable hours come from the opening-hour texts shown on the website, so the
//! page and the booking calendar cannot contradict each other.
use chrono::Weekday;
use rusqlite::Connection;

use crate::models::settings::SiteSetting;

pub const WEEKDAY: &str = "Mo–Fr 5:00–23:30 Uhr";
pub const SATURDAY: &str = "Sa 5:00–23:30 Uhr";
pub const STRIPE: &str = "Mo–Fr 5:00–23:30 Uhr · Sa 5:00–23:30 Uhr";
pub const STRIPE_SHORT: &str = "Mo–Sa 5:00–23:30 Uhr";

/// Opening and closing time in minutes after midnight.
pub type Range = (i64, i64);

pub struct OpeningHours {
    weekday: Option<Range>,
    saturday: Option<Range>,
}

impl OpeningHours {
    pub fn load(conn: &Connection) -> Self {
        let read = |key: &str, default: &str| {
            parse(&SiteSetting::get_or_default(conn, key, default))
                .unwrap_or_else(|| parse(default).expect("default opening hours are valid"))
        };
        OpeningHours { weekday: read("hours_weekday", WEEKDAY), saturday: read("hours_saturday", SATURDAY) }
    }

    /// None means closed.
    pub fn on(&self, day: Weekday) -> Option<Range> {
        match day {
            Weekday::Sun => None,
            Weekday::Sat => self.saturday,
            _ => self.weekday,
        }
    }
}

/// Reads "Mo–Fr 5:00–23:30 Uhr" or "Sa 9–19 Uhr". `Some(None)` is a closed day
/// ("Sa geschlossen"), `None` a text without exactly one usable time range.
pub fn parse(text: &str) -> Option<Option<Range>> {
    let chars: Vec<char> = text.chars().collect();
    let mut times = Vec::new();
    let mut i = 0;
    let digits = |from: usize| chars[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    while i < chars.len() {
        let length = digits(i);
        if length == 0 { i += 1; continue; }
        if length > 2 { return None; }
        let hour: i64 = chars[i..i + length].iter().collect::<String>().parse().ok()?;
        i += length;
        let mut minute = 0;
        if i + 1 < chars.len() && matches!(chars[i], ':' | '.') && digits(i + 1) > 0 {
            if digits(i + 1) != 2 { return None; }
            minute = chars[i + 1..i + 3].iter().collect::<String>().parse().ok()?;
            i += 3;
        }
        if minute > 59 || hour * 60 + minute > 24 * 60 { return None; }
        times.push(hour * 60 + minute);
    }
    match times[..] {
        [] if text.to_lowercase().contains("geschlossen") => Some(None),
        [open, close] if open < close => Some(Some((open, close))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_texts_used_on_the_website() {
        assert_eq!(parse("Mo–Fr 5:00–23:30 Uhr"), Some(Some((300, 1410))));
        assert_eq!(parse("Mo–Fr: 16:00 bis 22:00 Uhr"), Some(Some((960, 1320))));
        assert_eq!(parse("Sa 9–19 Uhr"), Some(Some((540, 1140))));
        assert_eq!(parse("Sa 8.30 - 24.00"), Some(Some((510, 1440))));
        assert_eq!(parse("Sa: geschlossen"), Some(None));
        for bad in ["", "nach Vereinbarung", "Mo–Fr ab 16 Uhr", "22:00–16:00", "9:00–12:00 und 14:00–18:00", "9:5–12:00", "8:00–25:00", "2026"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn follows_the_settings_and_falls_back_to_the_defaults() {
        let conn = crate::db::test_connection();
        let hours = OpeningHours::load(&conn);
        assert_eq!((hours.on(Weekday::Mon), hours.on(Weekday::Sat), hours.on(Weekday::Sun)), (Some((300, 1410)), Some((300, 1410)), None));
        SiteSetting::set(&conn, "hours_weekday", "Mo–Fr 10:00–12:00 Uhr").unwrap();
        SiteSetting::set(&conn, "hours_saturday", "Sa geschlossen").unwrap();
        let hours = OpeningHours::load(&conn);
        assert_eq!((hours.on(Weekday::Fri), hours.on(Weekday::Sat)), (Some((600, 720)), None));
        SiteSetting::set(&conn, "hours_weekday", "auf Anfrage").unwrap();
        assert_eq!(OpeningHours::load(&conn).on(Weekday::Fri), Some((300, 1410)));
    }
}
