use super::Domain;
use super::cookie::{Cookie, DomainSummary, SameSite, summarize};
use super::firefox_profile::profile_for_writing;
use super::links::first_link_in_store;
use super::sqlite::unknown_required_column;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags, Row, params};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

/// `moz_cookies` as Firefox 161 writes it.
pub const SCHEMA_V17: &str = "\
CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, lastAccessed INTEGER, creationTime INTEGER, isSecure INTEGER, isHttpOnly INTEGER, inBrowserElement INTEGER DEFAULT 0, sameSite INTEGER DEFAULT 0, schemeMap INTEGER DEFAULT 0, isPartitionedAttributeSet INTEGER DEFAULT 0, updateTime INTEGER, CONSTRAINT moz_uniqueid UNIQUE (name, host, path, originAttributes));
PRAGMA user_version = 17;
";

pub const STORE: &str = "cookies.sqlite";
/// Firefox stored `expiry` in seconds before Firefox 142; version 17 is Firefox 161's format.
const OLDEST_READ_VERSION: i64 = 17;
const FILLED: [&str; 15] = [
    "originAttributes",
    "name",
    "value",
    "host",
    "path",
    "expiry",
    "lastAccessed",
    "creationTime",
    "isSecure",
    "isHttpOnly",
    "inBrowserElement",
    "sameSite",
    "schemeMap",
    "isPartitionedAttributeSet",
    "updateTime",
];

#[derive(Debug, thiserror::Error)]
pub enum FirefoxError {
    #[error(
        "keek can't read this Firefox cookie store: {0}. Open Firefox once so it rewrites the store, and try again."
    )]
    Store(#[from] rusqlite::Error),
    #[error(
        "This Firefox cookie store has a column keek doesn't know, {column}, so keek left it unchanged. Update keek and try again."
    )]
    UnknownColumn { column: String },
    #[error(
        "keek can't prepare the Firefox profile in {path}: {source}. Check the folder's permissions, and try again."
    )]
    Profile { path: PathBuf, source: io::Error },
    #[error(
        "This Firefox cookie store is version {version}, and keek reads only version {OLDEST_READ_VERSION}, from Firefox 161, or later. Update Firefox, open it once, and try again."
    )]
    OldStore { version: i64 },
    #[error(
        "keek won't use {} in the saved Firefox profile, because it is a symbolic link and could lead outside it. Forget this Project's saved sign-ins with `keek sign-ins forget`, and sign in again.",
        .path.display()
    )]
    Link { path: PathBuf },
    #[error(
        "The saved Firefox profiles.ini names the profile {path}, which isn't a folder beside it, so keek wrote nothing. Forget this Project's saved sign-ins with `keek sign-ins forget`, and sign in again."
    )]
    ProfileOutside { path: String },
}

/// Turns what `first_link` found for `relative` below `root` into a refusal.
pub(super) fn refuse_found_link(
    root: &Path,
    relative: &Path,
    found: io::Result<Option<PathBuf>>,
) -> Result<(), FirefoxError> {
    match found {
        Ok(None) => Ok(()),
        Ok(Some(path)) => Err(FirefoxError::Link { path }),
        Err(source) => Err(FirefoxError::Profile {
            path: root.join(relative),
            source,
        }),
    }
}

pub fn domains(db: &Path, now: DateTime<Utc>) -> Result<Vec<DomainSummary>, FirefoxError> {
    let store = open(db)?;
    let mut statement = store.prepare(
        "SELECT host, lastAccessed, expiry FROM moz_cookies \
         WHERE originAttributes = '' AND host IS NOT NULL",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                micros(row.get::<_, Option<i64>>(1)?),
                expiry(row.get(2)?),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(summarize(rows, now))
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

/// Writes `cookies` into the profile Firefox opens from `root`, making one when there is none,
/// and returns how many it wrote. Each replaces the stored cookie with its host, name and path.
pub fn write_cookies(
    root: &Path,
    install_sections: &[String],
    cookies: &[Cookie],
    now: DateTime<Utc>,
) -> Result<usize, FirefoxError> {
    let db = profile_for_writing(root, install_sections)?.join(STORE);
    refuse_found_link(root, &db, first_link_in_store(root, &db))?;
    let db = root.join(db);
    let created = !db.is_file();
    let mut store =
        Connection::open_with_flags(db, OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    if created {
        store.execute_batch(SCHEMA_V17)?;
    }
    if let Some(column) = unknown_required_column(&store, "moz_cookies", &FILLED)? {
        return Err(FirefoxError::UnknownColumn { column });
    }
    let transaction = store.transaction()?;
    for cookie in cookies {
        transaction.execute(
            "DELETE FROM moz_cookies WHERE host = ?1 AND name = ?2 AND path = ?3 \
             AND originAttributes = ''",
            params![cookie.host, cookie.name, cookie.path],
        )?;
        transaction.execute(
            "INSERT INTO moz_cookies (originAttributes, name, value, host, path, expiry, \
             lastAccessed, creationTime, isSecure, isHttpOnly, inBrowserElement, sameSite, \
             schemeMap, isPartitionedAttributeSet, updateTime) \
             VALUES ('', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11, 0, ?12)",
            params![
                cookie.name,
                cookie.value,
                cookie.host,
                cookie.path,
                cookie.kept_until(now).timestamp_millis(),
                cookie.last_access.timestamp_micros(),
                cookie.created.timestamp_micros(),
                cookie.secure,
                cookie.http_only,
                stored_same_site(cookie.same_site),
                if cookie.secure { 2 } else { 1 },
                now.timestamp_micros(),
            ],
        )?;
    }
    transaction.commit()?;
    Ok(cookies.len())
}

fn open(db: &Path) -> Result<Connection, FirefoxError> {
    let store = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version: i64 = store.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < OLDEST_READ_VERSION {
        return Err(FirefoxError::OldStore { version });
    }
    Ok(store)
}

fn cookie(row: &Row<'_>) -> rusqlite::Result<Cookie> {
    Ok(Cookie {
        host: row.get(0)?,
        name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
        value: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        path: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
        expires: expiry(row.get(4)?),
        created: micros(row.get(5)?),
        last_access: micros(row.get(6)?),
        secure: row.get::<_, Option<bool>>(7)?.unwrap_or_default(),
        http_only: row.get::<_, Option<bool>>(8)?.unwrap_or_default(),
        same_site: same_site(row.get::<_, Option<i64>>(9)?.unwrap_or_default()),
    })
}

fn expiry(stored: Option<i64>) -> Option<DateTime<Utc>> {
    stored.and_then(DateTime::from_timestamp_millis)
}

fn micros(stored: Option<i64>) -> DateTime<Utc> {
    stored
        .and_then(DateTime::from_timestamp_micros)
        .unwrap_or_default()
}

fn stored_same_site(same_site: SameSite) -> i64 {
    match same_site {
        SameSite::None => 0,
        SameSite::Lax => 1,
        SameSite::Strict => 2,
        SameSite::Unspecified => 256,
    }
}

fn same_site(stored: i64) -> SameSite {
    match stored {
        0 => SameSite::None,
        1 => SameSite::Lax,
        2 => SameSite::Strict,
        _ => SameSite::Unspecified,
    }
}
