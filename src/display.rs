//! German display formats, shared by pages, e-mails and invoices.
use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeZone};
use std::collections::HashMap;

/// "1.690,00 €" with a no-break space, so the sign never wraps alone.
pub fn money(amount: f64) -> String {
    let cents = (amount.abs() * 100.0).round() as i64;
    let digits = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { grouped.push('.'); }
        grouped.push(c);
    }
    format!("{}{grouped},{:02}\u{a0}€", if amount < 0.0 && cents > 0 { "−" } else { "" }, cents % 100)
}

/// "Montag, 4. Januar 2027"
pub fn long_date(date: NaiveDate) -> String {
    const DAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
    const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
    format!("{}, {}. {} {}", DAYS[date.weekday().num_days_from_monday() as usize], date.day(), MONTHS[date.month0() as usize], date.year())
}

fn parse(value: &str) -> Option<NaiveDateTime> {
    ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"]
        .iter().find_map(|input| NaiveDateTime::parse_from_str(value, input).ok())
        .or_else(|| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok().and_then(|date| date.and_hms_opt(0, 0, 0)))
}

/// Formats stored Berlin wall-clock values; anything unreadable is returned unchanged.
pub fn format_date(value: &str, format: &str) -> String {
    parse(value).map(|date| date.format(format).to_string()).unwrap_or_else(|| value.to_owned())
}

/// Formats SQLite's UTC timestamps as Berlin time.
pub fn from_utc(value: &str, format: &str) -> String {
    parse(value).map(|date| chrono_tz::Europe::Berlin.from_utc_datetime(&date).format(format).to_string()).unwrap_or_else(|| value.to_owned())
}

/// German words for the internal status and type values.
pub fn label(value: &str) -> &str {
    match value {
        "confirmed" => "Bestätigt",
        "cancelled" => "Storniert",
        "completed" => "Abgeschlossen",
        "pending" => "Offen",
        "paid" => "Bezahlt",
        "single" => "Einzelsitzung",
        "pack" => "Paketguthaben",
        "blocked" => "Blockiert",
        other => other,
    }
}

pub fn register_filters(tera: &mut tera::Tera) {
    fn format_arg(args: &HashMap<String, tera::Value>) -> &str {
        args.get("format").and_then(|v| v.as_str()).unwrap_or("%d.%m.%Y %H:%M")
    }
    tera.register_filter("format_date", |value: &tera::Value, args: &HashMap<String, tera::Value>|
        Ok(tera::Value::String(format_date(value.as_str().unwrap_or(""), format_arg(args)))));
    tera.register_filter("from_utc", |value: &tera::Value, args: &HashMap<String, tera::Value>|
        Ok(tera::Value::String(from_utc(value.as_str().unwrap_or(""), format_arg(args)))));
    tera.register_filter("money", |value: &tera::Value, _: &HashMap<String, tera::Value>|
        Ok(tera::Value::String(money(value.as_f64().unwrap_or(0.0)))));
    tera.register_filter("label", |value: &tera::Value, _: &HashMap<String, tera::Value>|
        Ok(tera::Value::String(label(value.as_str().unwrap_or("")).to_owned())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_formats() {
        assert_eq!(money(1690.0), "1.690,00\u{a0}€");
        assert_eq!(money(210.5), "210,50\u{a0}€");
        assert_eq!(money(0.0), "0,00\u{a0}€");
        assert_eq!(long_date(NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()), "Montag, 4. Januar 2027");
        assert_eq!(from_utc("2026-12-31 23:30:00", "%d.%m.%Y %H:%M"), "01.01.2027 00:30");
        assert_eq!(from_utc("2026-07-01 10:00:00", "%H:%M"), "12:00");
        assert_eq!(format_date("2027-01-04", "%d.%m.%Y"), "04.01.2027");
    }

    #[test]
    fn invalid_unicode_dates_are_not_sliced_at_byte_boundaries() {
        let value = "äöü日本語ungültiges Datum";
        assert_eq!(format_date(value, "%d.%m.%Y"), value);
        assert_eq!(format_date("2026-10-08 16:30", "%d.%m.%Y %H:%M"), "08.10.2026 16:30");
    }

    /// Every page must parse, including the custom filters it uses.
    #[test]
    fn all_templates_parse() {
        let mut tera = tera::Tera::new("templates/**/*.html").unwrap();
        register_filters(&mut tera);
        assert!(tera.get_template_names().count() > 20);
    }
}
