use super::Domain;
use super::cookie::{Cookie, DomainSummary, SameSite, summarize};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags, Row};
use std::collections::BTreeSet;
use std::path::Path;

/// `moz_cookies` as Firefox 161 writes it.
pub const SCHEMA_V17: &str = "\
CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, lastAccessed INTEGER, creationTime INTEGER, isSecure INTEGER, isHttpOnly INTEGER, inBrowserElement INTEGER DEFAULT 0, sameSite INTEGER DEFAULT 0, schemeMap INTEGER DEFAULT 0, isPartitionedAttributeSet INTEGER DEFAULT 0, updateTime INTEGER, CONSTRAINT moz_uniqueid UNIQUE (name, host, path, originAttributes));
PRAGMA user_version = 17;
";

pub const STORE: &str = "cookies.sqlite";

#[derive(Debug, thiserror::Error)]
pub enum FirefoxError {
    #[error(
        "keek can't read this Firefox cookie store: {0}. Open Firefox once so it rewrites the store, and try again."
    )]
    Store(#[from] rusqlite::Error),
}

pub fn domains(db: &Path) -> Result<Vec<DomainSummary>, FirefoxError> {
    let store = open(db)?;
    let mut statement = store.prepare(
        "SELECT host, lastAccessed FROM moz_cookies WHERE originAttributes = '' AND host IS NOT NULL",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                micros(row.get::<_, Option<i64>>(1)?),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(summarize(rows))
}

pub fn read_cookies(db: &Path, domains: &BTreeSet<Domain>) -> Result<Vec<Cookie>, FirefoxError> {
    let store = open(db)?;
    let mut statement = store.prepare(
        "SELECT host, name, value, path, expiry, creationTime, lastAccessed, isSecure, \
         isHttpOnly, sameSite FROM moz_cookies \
         WHERE originAttributes = '' AND host IS NOT NULL ORDER BY host, name, path",
    )?;
    let cookies = statement
        .query_map([], cookie)?
        .filter(|cookie| {
            cookie.as_ref().map_or(true, |cookie| {
                domains.contains(&Domain::from_host(&cookie.host))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(cookies)
}

fn open(db: &Path) -> Result<Connection, FirefoxError> {
    Ok(Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

fn cookie(row: &Row<'_>) -> rusqlite::Result<Cookie> {
    Ok(Cookie {
        host: row.get(0)?,
        name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
        value: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        path: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
        expires: row
            .get::<_, Option<i64>>(4)?
            .and_then(DateTime::from_timestamp_millis),
        created: micros(row.get(5)?),
        last_access: micros(row.get(6)?),
        secure: row.get::<_, Option<bool>>(7)?.unwrap_or_default(),
        http_only: row.get::<_, Option<bool>>(8)?.unwrap_or_default(),
        same_site: same_site(row.get::<_, Option<i64>>(9)?.unwrap_or_default()),
    })
}

fn micros(stored: Option<i64>) -> DateTime<Utc> {
    stored
        .and_then(DateTime::from_timestamp_micros)
        .unwrap_or_default()
}

fn same_site(stored: i64) -> SameSite {
    match stored {
        0 => SameSite::None,
        1 => SameSite::Lax,
        2 => SameSite::Strict,
        _ => SameSite::Unspecified,
    }
}
