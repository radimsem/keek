use super::Domain;
use super::chromium::{self, ChromiumError, Keys, SCHEMA_V24};
use super::cookie::{Cookie, SameSite};
use super::crypto::{PEANUTS, chromium_key};
use super::firefox::{self, FirefoxError, SCHEMA_V17};
use super::stores_tests::{chromium_store, firefox_store};
use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Connection;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const INSTALL: &str = "Install4F96D1932A9F858E";

fn now() -> DateTime<Utc> {
    "2026-12-07T10:00:00Z".parse().unwrap()
}

fn cookie(host: &str, value: &str, expires: Option<DateTime<Utc>>) -> Cookie {
    Cookie {
        host: host.into(),
        name: "session".into(),
        value: value.into(),
        path: "/".into(),
        expires,
        created: now() - TimeDelta::days(2),
        last_access: now() - TimeDelta::hours(1),
        secure: true,
        http_only: true,
        same_site: SameSite::Lax,
    }
}

fn picked(name: &str) -> BTreeSet<Domain> {
    BTreeSet::from([Domain::from_host(name)])
}

fn peanuts() -> Keys {
    Keys {
        v10: chromium_key(PEANUTS),
        v11: None,
    }
}

fn firefox_rows(db: &Path) -> Vec<(String, i64, i64, i64, i64, i64)> {
    let store = Connection::open(db).unwrap();
    let mut statement = store
        .prepare(
            "SELECT value, expiry, creationTime, lastAccessed, sameSite, schemeMap FROM moz_cookies",
        )
        .unwrap();
    statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn user_version(db: &Path) -> i64 {
    Connection::open(db)
        .unwrap()
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn imported_cookies_open_in_a_chromium_store_with_the_basic_key() {
    let root = tempfile::tempdir().unwrap();
    let expires = now() + TimeDelta::days(7);
    let written = chromium::write_cookies(
        root.path(),
        &[cookie(".claude.ai", "made-up-a", Some(expires))],
        now(),
    )
    .unwrap();
    assert_eq!(written, 1);

    let db = root.path().join("Default/Cookies");
    let version: String = Connection::open(&db)
        .unwrap()
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(version, "24");
    let read = chromium::read_cookies(&db, &picked("claude.ai"), &peanuts()).unwrap();
    assert_eq!(read.len(), 1);
    let read = &read[0];
    assert_eq!(
        (read.host.as_str(), read.name.as_str(), read.path.as_str()),
        (".claude.ai", "session", "/")
    );
    assert_eq!(read.value, "made-up-a");
    assert_eq!(read.expires, Some(expires));
    assert!(read.secure && read.http_only);
    assert_eq!(read.same_site, SameSite::Lax);

    chromium::write_cookies(
        root.path(),
        &[cookie(".claude.ai", "made-up-b", Some(expires))],
        now(),
    )
    .unwrap();
    let values: Vec<_> = chromium::read_cookies(&db, &picked("claude.ai"), &peanuts())
        .unwrap()
        .into_iter()
        .map(|cookie| cookie.value)
        .collect();
    assert_eq!(values, ["made-up-b"]);
}

#[test]
fn firefox_gets_plain_cookies_in_milliseconds_and_microseconds() {
    let root = tempfile::tempdir().unwrap();
    let expires = now() + TimeDelta::days(7);
    let imported = cookie(".claude.ai", "made-up-a", Some(expires));
    firefox::write_cookies(root.path(), &[], std::slice::from_ref(&imported), now()).unwrap();

    let db = root.path().join("keek.default-release/cookies.sqlite");
    assert_eq!(
        firefox_rows(&db),
        [(
            "made-up-a".to_owned(),
            expires.timestamp_millis(),
            imported.created.timestamp_micros(),
            imported.last_access.timestamp_micros(),
            1,
            2,
        )]
    );
}

#[test]
fn a_missing_firefox_profile_is_created_for_this_firefox_install() {
    let root = tempfile::tempdir().unwrap();
    firefox::write_cookies(
        root.path(),
        &[INSTALL.into()],
        &[cookie(".claude.ai", "made-up-a", None)],
        now(),
    )
    .unwrap();

    let profiles = fs::read_to_string(root.path().join("profiles.ini")).unwrap();
    assert!(
        profiles.contains("Path=keek.default-release\n"),
        "{profiles}"
    );
    assert!(profiles.contains("Default=1\n"), "{profiles}");
    assert!(
        profiles.contains(&format!("[{INSTALL}]\nDefault=keek.default-release\n")),
        "{profiles}"
    );
    let installs = fs::read_to_string(root.path().join("installs.ini")).unwrap();
    assert!(
        installs.contains("[4F96D1932A9F858E]\nDefault=keek.default-release\n"),
        "{installs}"
    );
    assert_eq!(
        user_version(&root.path().join("keek.default-release/cookies.sqlite")),
        17
    );
}

#[test]
fn an_existing_firefox_profile_gets_the_cookies_of_its_install_default() {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("profiles.ini"),
        format!(
            "[Profile1]\nName=other\nIsRelative=1\nPath=b.other\nDefault=1\n\n\
             [Profile0]\nName=default-release\nIsRelative=1\nPath=a.default-release\n\n\
             [{INSTALL}]\nDefault=a.default-release\nLocked=1\n"
        ),
    )
    .unwrap();
    drop(firefox_store(
        &root.path().join("a.default-release/cookies.sqlite"),
    ));

    firefox::write_cookies(
        root.path(),
        &[INSTALL.into()],
        &[cookie(".claude.ai", "made-up-a", None)],
        now(),
    )
    .unwrap();
    assert_eq!(
        firefox_rows(&root.path().join("a.default-release/cookies.sqlite")).len(),
        1
    );
    assert!(!root.path().join("b.other").exists());
}

#[test]
fn a_session_cookie_is_kept_for_24_hours_after_the_import() {
    let session_cookie = [cookie(".claude.ai", "made-up-a", None)];
    let kept_until = now() + TimeDelta::hours(24);

    let root = tempfile::tempdir().unwrap();
    chromium::write_cookies(root.path(), &session_cookie, now()).unwrap();
    let read = chromium::read_cookies(
        &root.path().join("Default/Cookies"),
        &picked("claude.ai"),
        &peanuts(),
    )
    .unwrap();
    assert_eq!(read[0].expires, Some(kept_until));

    let root = tempfile::tempdir().unwrap();
    firefox::write_cookies(root.path(), &[], &session_cookie, now()).unwrap();
    let rows = firefox_rows(&root.path().join("keek.default-release/cookies.sqlite"));
    assert_eq!(rows[0].1, kept_until.timestamp_millis());
}

#[test]
fn a_store_with_a_required_column_keek_does_not_know_is_left_untouched() {
    let imported = [cookie(".claude.ai", "made-up-a", None)];
    let count = |db: &Path, table: &str| -> i64 {
        Connection::open(db)
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    };

    let root = tempfile::tempdir().unwrap();
    let db = root.path().join("Default/Cookies");
    chromium_store(&db)
        .execute_batch("ALTER TABLE cookies ADD COLUMN made_up INTEGER NOT NULL DEFAULT 0")
        .unwrap();
    chromium::write_cookies(root.path(), &imported, now()).unwrap();
    assert_eq!(count(&db, "cookies"), 1);

    let root = tempfile::tempdir().unwrap();
    let db = root.path().join("Default/Cookies");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    Connection::open(&db)
        .unwrap()
        .execute_batch(&SCHEMA_V24.replace(
            "has_cross_site_ancestor INTEGER NOT NULL)",
            "has_cross_site_ancestor INTEGER NOT NULL,made_up INTEGER NOT NULL)",
        ))
        .unwrap();
    let error = chromium::write_cookies(root.path(), &imported, now()).unwrap_err();
    assert!(
        matches!(&error, ChromiumError::UnknownColumn { column } if column == "made_up"),
        "{error}"
    );
    assert_eq!(count(&db, "cookies"), 0);

    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("profiles.ini"),
        "[Profile0]\nName=default-release\nIsRelative=1\nPath=a.default-release\nDefault=1\n",
    )
    .unwrap();
    let db = root.path().join("a.default-release/cookies.sqlite");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    Connection::open(&db)
        .unwrap()
        .execute_batch(&SCHEMA_V17.replace(
            "updateTime INTEGER,",
            "updateTime INTEGER, made_up INTEGER NOT NULL,",
        ))
        .unwrap();
    let error = firefox::write_cookies(root.path(), &[], &imported, now()).unwrap_err();
    assert!(
        matches!(&error, FirefoxError::UnknownColumn { column } if column == "made_up"),
        "{error}"
    );
    assert_eq!(count(&db, "moz_cookies"), 0);
}
