use rusqlite::{Connection, Result, params};
use bcrypt::{hash, DEFAULT_COST};
use log::info;

pub fn initialize(db_path: &str, admin_email: &str, admin_password: &str) -> Result<Connection> {
    // Ensure data directory exists
    if let Some(parent) = std::path::Path::new(db_path).parent() {
        std::fs::create_dir_all(parent).expect("Failed to create data directory");
    }

    let conn = Connection::open(db_path)?;

    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;

    create_tables(&conn)?;
    crate::analytics::create_tables(&conn)?;
    migrate_existing_db(&conn)?;
    seed_settings(&conn)?;
    seed_faqs(&conn)?;
    crate::marketing::migrate_content(&conn)?;
    crate::marketing::migrate_location_rottweil(&conn)?;
    crate::marketing::migrate_offer_2026_11(&conn)?;
    crate::marketing::migrate_google_reviews_2026_11(&conn)?;
    seed_admin(&conn, admin_email, admin_password)?;

    info!("Database initialized at {}", db_path);
    Ok(conn)
}

/// All dependent records must be removed together, including the waitlist.
pub(crate) fn delete_customer(conn: &Connection, customer_id: i64) -> Result<bool> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let email: String = tx.query_row(
        "SELECT email FROM customers WHERE id = ?1 AND is_admin = 0",
        [customer_id], |row| row.get(0),
    )?;
    tx.execute("DELETE FROM booking_requests WHERE email = ?1 COLLATE NOCASE", [email])?;
    tx.execute("DELETE FROM waitlist WHERE customer_id = ?1", [customer_id])?;
    // Retain only accounting evidence, never passwords, phone, health or session data.
    let customer = crate::models::customer::Customer::find_by_id(&tx, customer_id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let payments = crate::models::payment::Payment::find_by_customer(&tx, customer_id)?;
    let business = crate::models::settings::SiteSetting::get_public(&tx)?;
    for payment in payments {
        let appointment = payment.appointment_id.and_then(|id| crate::models::appointment::Appointment::find_by_id(&tx,id).ok().flatten());
        let service = appointment.map(|a| serde_json::json!({"name":"Gantke® Faszienbehandlung (Wellness- und Körperarbeit)","start":a.start_time,"end":a.end_time,"home_visit":a.is_home_visit,"status":a.status}));
        let record = serde_json::json!({"payment_id":payment.id,"amount":payment.amount,"payment_type":payment.payment_type,"status":payment.status,"paid_at":payment.paid_at,"created_at":payment.created_at,
            "recipient":{"name":customer.full_name(),"street":customer.street,"zip_code":customer.zip_code,"city":customer.city},"supplier":business,"service":service});
        tx.execute("INSERT INTO retained_invoices(payment_id,record_json,retain_until) VALUES(?1,?2,date(?3,'start of year','+9 years'))",params![payment.id,record.to_string(),payment.created_at])?;
    }
    tx.execute("DELETE FROM email_outbox WHERE recipient=?1 COLLATE NOCASE AND subject NOT LIKE '%Widerruf%'", [&customer.email])?;
    tx.execute("DELETE FROM payments WHERE customer_id = ?1", [customer_id])?;
    tx.execute("DELETE FROM appointments WHERE customer_id = ?1", [customer_id])?;
    tx.execute("DELETE FROM credit_packages WHERE customer_id = ?1", [customer_id])?;
    let deleted = tx.execute("DELETE FROM customers WHERE id = ?1 AND is_admin = 0", [customer_id])?;
    tx.commit()?;
    Ok(deleted == 1)
}

#[cfg(test)]
pub(crate) fn test_connection() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    create_tables(&conn).unwrap();
    migrate_existing_db(&conn).unwrap();
    seed_settings(&conn).unwrap();
    conn
}

fn create_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch("
        CREATE TABLE IF NOT EXISTS customers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            email TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            first_name TEXT NOT NULL DEFAULT '',
            last_name TEXT NOT NULL DEFAULT '',
            phone TEXT NOT NULL DEFAULT '',
            street TEXT NOT NULL DEFAULT '',
            zip_code TEXT NOT NULL DEFAULT '',
            city TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            is_admin INTEGER NOT NULL DEFAULT 0,
            reset_token TEXT,
            reset_token_expires TEXT,
            email_verified INTEGER NOT NULL DEFAULT 0,
            verification_token TEXT,
            verification_token_expires TEXT,
            pending_email TEXT,
            calendar_token TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS appointments (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            customer_id INTEGER NOT NULL,
            start_time TEXT NOT NULL,
            end_time TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'confirmed',
            appointment_type TEXT NOT NULL DEFAULT 'single',
            credit_package_id INTEGER REFERENCES credit_packages(id),
            is_home_visit INTEGER NOT NULL DEFAULT 0,
            notes TEXT NOT NULL DEFAULT '',
            therapist_notes TEXT NOT NULL DEFAULT '',
            reminder_sent INTEGER NOT NULL DEFAULT 0,
            review_reminder_sent INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (customer_id) REFERENCES customers(id)
        );

        CREATE TABLE IF NOT EXISTS waitlist (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            customer_id INTEGER NOT NULL,
            date TEXT NOT NULL,
            notified INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (customer_id) REFERENCES customers(id)
        );

        CREATE TABLE IF NOT EXISTS payments (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            customer_id INTEGER NOT NULL,
            appointment_id INTEGER,
            amount REAL NOT NULL,
            payment_type TEXT NOT NULL DEFAULT 'single',
            status TEXT NOT NULL DEFAULT 'pending',
            notes TEXT NOT NULL DEFAULT '',
            paid_at TEXT,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (customer_id) REFERENCES customers(id),
            FOREIGN KEY (appointment_id) REFERENCES appointments(id)
        );

        CREATE TABLE IF NOT EXISTS credit_packages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            customer_id INTEGER NOT NULL,
            total_sessions INTEGER NOT NULL DEFAULT 10,
            used_sessions INTEGER NOT NULL DEFAULT 0,
            price_per_session REAL NOT NULL,
            valid_until TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            FOREIGN KEY (customer_id) REFERENCES customers(id)
        );

        CREATE TABLE IF NOT EXISTS faqs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            question TEXT NOT NULL,
            answer_html TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS reviews (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            author_name TEXT NOT NULL,
            author_location TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL,
            stars INTEGER NOT NULL DEFAULT 5,
            sort_order INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );

        CREATE TABLE IF NOT EXISTS booking_requests (
            token TEXT PRIMARY KEY, date TEXT NOT NULL, time TEXT NOT NULL,
            first_name TEXT NOT NULL, last_name TEXT NOT NULL, email TEXT NOT NULL, phone TEXT NOT NULL,
            is_home_visit INTEGER NOT NULL DEFAULT 0, street TEXT NOT NULL DEFAULT '', zip_code TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '',
            expires_at TEXT NOT NULL, consumed_at TEXT, created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS booking_sources (
            appointment_id INTEGER PRIMARY KEY REFERENCES appointments(id) ON DELETE CASCADE, source TEXT NOT NULL, city TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS revoked_sessions (jti TEXT PRIMARY KEY, expires_at INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS withdrawals (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL, contract TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')), processed_at TEXT
        );
        CREATE TABLE IF NOT EXISTS email_outbox (
            id INTEGER PRIMARY KEY AUTOINCREMENT, recipient TEXT NOT NULL, subject TEXT NOT NULL, body TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')), attempts INTEGER NOT NULL DEFAULT 0,
            sent_at TEXT, claimed_until TEXT
        );
        CREATE TABLE IF NOT EXISTS booking_terms (
            appointment_id INTEGER PRIMARY KEY REFERENCES appointments(id) ON DELETE CASCADE,
            version TEXT NOT NULL, early_start_requested INTEGER NOT NULL DEFAULT 0,
            agreed_total REAL NOT NULL, duration_min INTEGER NOT NULL, terms_text TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS retained_invoices (
            payment_id INTEGER PRIMARY KEY, record_json TEXT NOT NULL, retain_until TEXT NOT NULL,
            archived_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS site_settings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            setting_key TEXT NOT NULL UNIQUE,
            setting_value TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );
    ")?;
    Ok(())
}

/// Migrate existing databases that were created before new columns were added.
fn migrate_existing_db(conn: &Connection) -> Result<()> {
    // SQLite does not support ALTER TABLE ADD COLUMN IF NOT EXISTS,
    // so we attempt each ALTER and ignore the error if column already exists.
    let migrations = vec![
        "ALTER TABLE customers ADD COLUMN email_verified INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE customers ADD COLUMN verification_token TEXT",
        "ALTER TABLE customers ADD COLUMN verification_token_expires TEXT",
        "ALTER TABLE customers ADD COLUMN calendar_token TEXT",
        "ALTER TABLE customers ADD COLUMN pending_email TEXT",
        "ALTER TABLE appointments ADD COLUMN therapist_notes TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE appointments ADD COLUMN reminder_sent INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE appointments ADD COLUMN review_reminder_sent INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE reviews ADD COLUMN publication_approved INTEGER NOT NULL DEFAULT 0",
        "CREATE TABLE IF NOT EXISTS waitlist (id INTEGER PRIMARY KEY AUTOINCREMENT, customer_id INTEGER NOT NULL, date TEXT NOT NULL, notified INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL DEFAULT (datetime('now')), FOREIGN KEY (customer_id) REFERENCES customers(id))",
    ];
    for sql in migrations {
        let _ = conn.execute_batch(sql); // ignore "duplicate column" error
    }
    // Do not silently ignore migration failures for the credit-to-booking link.
    let has_credit_link: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('appointments') WHERE name = 'credit_package_id')",
        [], |row| row.get(0),
    )?;
    if !has_credit_link {
        conn.execute_batch("ALTER TABLE appointments ADD COLUMN credit_package_id INTEGER REFERENCES credit_packages(id)")?;
    }
    Ok(())
}

fn seed_settings(conn: &Connection) -> Result<()> {
    let defaults = vec![
        ("price_single", "195"),
        ("price_pack", "169"),
        ("price_pack_count", "10"),
        ("price_pack_small", "185"),
        ("price_pack_small_count", "3"),
        ("home_visit_surcharge", "15"),
        ("appointment_duration_min", "90"),
        ("appointment_break_min", "0"),
        ("hours_weekday", crate::hours::WEEKDAY),
        ("hours_saturday", crate::hours::SATURDAY),
        ("hours_stripe", crate::hours::STRIPE),
        ("hours_stripe_short", crate::hours::STRIPE_SHORT),
        ("phone", "+49 152 34 00 72 25"),
        ("phone_raw", "+4915234007225"),
        ("email_contact", "termin@faszienbehandlung.jetzt"),
        ("address_street", "Im Kapellenösch 9"),
        ("address_zip", "78628"),
        ("address_city", "Rottweil"),
        ("address_region", "Baden-Württemberg"),
        ("location_short", "Rottweil"),
        ("location_note", ""),
        ("service_area", "Landkreis Rottweil, Landkreis Tuttlingen, Schwarzwald-Baar-Kreis"),
        ("travel_times", ""),
        ("geo_region", "DE-BW"),
        ("geo_lat", ""),
        ("geo_lng", ""),
        ("cancellation_hours", "24"),
        ("google_reviews_url", ""),
        ("nextcloud_caldav_url", ""),
        ("nextcloud_caldav_username", ""),
        ("nextcloud_caldav_password", ""),
        ("nextcloud_base_url", ""),
        ("nextcloud_oauth_client_id", ""),
        ("nextcloud_oauth_client_secret", ""),
        ("nextcloud_oauth_state", ""),
        ("nextcloud_access_token", ""),
        ("nextcloud_refresh_token", ""),
        ("nextcloud_token_expiry", ""),
        ("nextcloud_all_calendar_urls", ""),
        ("nextcloud_primary_calendar_url", ""),
    ];
    for (key, value) in defaults {
        conn.execute(
            "INSERT OR IGNORE INTO site_settings (setting_key, setting_value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }
    Ok(())
}

fn seed_faqs(conn: &Connection) -> Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM faqs", [], |row| row.get(0))?;
    if count > 0 { return Ok(()); }

    let faqs = crate::marketing::FAQS;
    for (order, question, answer) in faqs {
        conn.execute(
            "INSERT INTO faqs (question, answer_html, sort_order) VALUES (?1, ?2, ?3)",
            params![question, answer, order],
        )?;
    }
    Ok(())
}

fn seed_admin(conn: &Connection, email: &str, password: &str) -> Result<()> {
    let existing: Option<(i64, String, String)> = conn.prepare(
        "SELECT id, email, password_hash FROM customers WHERE is_admin = 1"
    )?.query_row([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
    .ok();

    match existing {
        Some((id, existing_email, existing_hash)) => {
            if existing_email != email {
                conn.execute(
                    "UPDATE customers SET email = ?1, updated_at = datetime('now') WHERE id = ?2",
                    params![email, id],
                )?;
                info!("Admin email updated to: {}", email);
            }
            if !bcrypt::verify(password, &existing_hash).unwrap_or(false) {
                let new_hash = hash(password, DEFAULT_COST).expect("Failed to hash admin password");
                conn.execute(
                    "UPDATE customers SET password_hash = ?1, updated_at = datetime('now') WHERE id = ?2",
                    params![new_hash, id],
                )?;
                info!("Admin password updated for: {}", email);
            }
            // Ensure admin is verified and has a calendar token
            conn.execute(
                "UPDATE customers SET email_verified = 1, calendar_token = COALESCE(calendar_token, lower(hex(randomblob(16)))) WHERE id = ?1",
                params![id],
            )?;
        }
        None => {
            let password_hash = hash(password, DEFAULT_COST).expect("Failed to hash admin password");
            conn.execute(
                "INSERT INTO customers (email, password_hash, first_name, last_name, is_admin, email_verified, calendar_token) VALUES (?1, ?2, 'Admin', 'Admin', 1, 1, lower(hex(randomblob(16))))",
                params![email, password_hash],
            )?;
            info!("Admin account created with email: {}", email);
        }
    }
    Ok(())
}

#[cfg(test)]
mod security_tests {
    use super::*;

    fn customer_with_records(conn: &Connection) -> i64 {
        conn.execute("INSERT INTO customers(email,password_hash) VALUES('delete@example.com','test')", []).unwrap();
        let id = conn.last_insert_rowid();
        conn.execute("INSERT INTO waitlist(customer_id,date) VALUES(?1,'2030-01-01')", [id]).unwrap();
        conn.execute("INSERT INTO appointments(customer_id,start_time,end_time) VALUES(?1,'2030-01-01 16:00:00','2030-01-01 17:30:00')", [id]).unwrap();
        let appointment_id = conn.last_insert_rowid();
        conn.execute("INSERT INTO booking_sources(appointment_id,source,city) VALUES(?1,'Google','Test')", [appointment_id]).unwrap();
        conn.execute("INSERT INTO payments(customer_id,appointment_id,amount) VALUES(?1,?2,100)", params![id,appointment_id]).unwrap();
        conn.execute("INSERT INTO booking_requests(token,date,time,first_name,last_name,email,phone,expires_at) VALUES('delete-token','2030-01-01','16:00','Test','Test','delete@example.com','123',datetime('now','+1 hour'))", []).unwrap();
        id
    }

    #[test]
    fn account_deletion_removes_waitlist_and_booking_requests_atomically() {
        let conn = test_connection();
        let id = customer_with_records(&conn);
        assert!(delete_customer(&conn, id).unwrap());
        let record: String = conn.query_row("SELECT record_json FROM retained_invoices",[],|r|r.get(0)).unwrap();
        assert!(record.contains("2030-01-01"));
        assert!(!record.contains("password") && !record.contains("therapist_notes"));
        for table in ["customers", "appointments", "payments", "waitlist", "booking_requests", "booking_sources"] {
            let count: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap();
            assert_eq!(count, 0, "remaining rows in {table}");
        }
    }

    #[test]
    fn failed_account_deletion_rolls_back_dependent_records() {
        let conn = test_connection();
        let id = customer_with_records(&conn);
        conn.execute_batch("CREATE TRIGGER prevent_delete BEFORE DELETE ON customers BEGIN SELECT RAISE(ABORT, 'test failure'); END;").unwrap();
        assert!(delete_customer(&conn, id).is_err());
        for table in ["customers", "appointments", "payments", "waitlist", "booking_requests", "booking_sources"] {
            let count: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap();
            assert_eq!(count, 1, "rollback lost rows in {table}");
        }
    }

    #[test]
    fn credit_link_migration_is_idempotent_for_existing_databases() {
        let conn = test_connection();
        conn.execute("ALTER TABLE appointments DROP COLUMN credit_package_id", []).unwrap();
        migrate_existing_db(&conn).unwrap();
        migrate_existing_db(&conn).unwrap();
        let columns: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('appointments') WHERE name='credit_package_id'", [], |row| row.get(0)).unwrap();
        assert_eq!(columns, 1);
    }
}
