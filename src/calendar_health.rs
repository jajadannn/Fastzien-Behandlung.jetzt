//! Watches the Nextcloud connection. Without it nobody can book online, so the
//! admin area shows the outage and the practice gets an e-mail.
use rusqlite::{params, Connection};
use std::sync::Mutex;

use crate::caldav::{self, CalDavAuth};
use crate::models::settings::SiteSetting;

const SINCE: &str = "calendar_error_since";
const ALERTED: &str = "calendar_alert_sent";

/// Asks the calendar for tomorrow and stores the result. True also when no
/// calendar is connected, because booking then works without one.
pub async fn check(db: &Mutex<Connection>) -> bool {
    let (token, token_urls, url, user, pass) = {
        let conn = db.lock().unwrap_or_else(|e| e.into_inner());
        let get = |key: &str| SiteSetting::get_or_default(&conn, key, "");
        (get("nextcloud_access_token"), get("nextcloud_all_calendar_urls"), get("nextcloud_caldav_url"), get("nextcloud_caldav_username"), get("nextcloud_caldav_password"))
    };
    let tomorrow = (chrono::Utc::now().with_timezone(&chrono_tz::Europe::Berlin) + chrono::Duration::days(1)).date_naive();
    let ok = if !token.is_empty() && !token_urls.is_empty() {
        let urls: Vec<String> = token_urls.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
        match crate::handlers::oauth_handler::ensure_valid_token(db).await {
            Some(token) => caldav::fetch_busy_periods_multi(&urls, &CalDavAuth::Bearer(token), &tomorrow).await.is_ok(),
            None => false,
        }
    } else if !url.is_empty() {
        caldav::fetch_busy_periods_multi(&[url], &CalDavAuth::Basic { user, pass }, &tomorrow).await.is_ok()
    } else {
        true
    };
    record(&db.lock().unwrap_or_else(|e| e.into_inner()), ok);
    ok
}

/// For pages: do not let a hanging calendar server block the admin area.
pub async fn check_quickly(db: &Mutex<Connection>) {
    if tokio::time::timeout(std::time::Duration::from_secs(6), check(db)).await.is_err() {
        record(&db.lock().unwrap_or_else(|e| e.into_inner()), false);
    }
}

pub fn record(conn: &Connection, ok: bool) {
    let failing = !SiteSetting::get_or_default(conn, SINCE, "").is_empty();
    if ok && failing {
        let _ = SiteSetting::set(conn, SINCE, "");
        let _ = SiteSetting::set(conn, ALERTED, "");
    } else if !ok && !failing {
        let _ = conn.execute("INSERT INTO site_settings(setting_key,setting_value) VALUES(?1,datetime('now')) ON CONFLICT(setting_key) DO UPDATE SET setting_value=datetime('now')", [SINCE]);
    }
}

/// Queues one e-mail per day once an outage lasts longer than half an hour.
pub fn queue_alert(conn: &Connection, admin_email: &str, base_url: &str) -> rusqlite::Result<bool> {
    let (since, alerted) = (SiteSetting::get_or_default(conn, SINCE, ""), SiteSetting::get_or_default(conn, ALERTED, ""));
    let due: bool = conn.query_row(
        "SELECT ?1 != '' AND ?1 <= datetime('now','-30 minutes') AND (?2 = '' OR ?2 <= datetime('now','-1 day'))",
        params![since, alerted], |row| row.get(0))?;
    if !due { return Ok(false); }
    let text = format!("Hallo Thilo,\n\nseit {} Uhr erreicht die Website deinen Nextcloud-Kalender nicht. So lange kann niemand online einen Termin buchen.\n\nSo behebst du es:\n1. Einstellungen öffnen: {}/admin/settings\n2. Unter „Nextcloud Kalender-Verbindung“ auf „Neu verbinden“ klicken und in Nextcloud zustimmen.\n\nDiese Nachricht kommt einmal am Tag, bis die Verbindung wieder steht.",
        crate::display::from_utc(&since, "%d.%m.%Y, %H:%M"), base_url.trim_end_matches('/'));
    crate::email::enqueue_text(conn, admin_email, "Online-Buchung gestört: Kalender nicht erreichbar", &text)?;
    conn.execute("INSERT INTO site_settings(setting_key,setting_value) VALUES(?1,datetime('now')) ON CONFLICT(setting_key) DO UPDATE SET setting_value=datetime('now')", [ALERTED])?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lasting_outage_is_mailed_once_a_day_until_it_is_fixed() {
        let conn = crate::db::test_connection();
        let mails = || conn.query_row("SELECT COUNT(*) FROM email_outbox", [], |r| r.get::<_, i64>(0)).unwrap();
        let alert = || queue_alert(&conn, "admin@example.test", "https://example.test/").unwrap();
        assert!(!alert());
        record(&conn, false);
        assert!(!alert(), "a short interruption is not reported");
        conn.execute("UPDATE site_settings SET setting_value=datetime('now','-2 hours') WHERE setting_key=?1", [SINCE]).unwrap();
        record(&conn, false);
        assert!(alert());
        assert!(!alert());
        assert_eq!(mails(), 1);
        conn.execute("UPDATE site_settings SET setting_value=datetime('now','-25 hours') WHERE setting_key=?1", [ALERTED]).unwrap();
        assert!(alert());
        record(&conn, true);
        assert!(!alert());
        assert_eq!(SiteSetting::get_or_default(&conn, SINCE, "x"), "");
    }

    #[actix_web::test]
    async fn booking_without_a_connected_calendar_is_not_an_outage() {
        let db = Mutex::new(crate::db::test_connection());
        assert!(check(&db).await);
    }
}
