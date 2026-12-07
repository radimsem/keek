use super::Domain;
use super::cookie::{Cookie, DomainSummary, SameSite, summarize};
use super::crypto::{self, CryptoError};
use super::links::first_link_in_store;
use super::sqlite::unknown_required_column;
use chrono::{DateTime, Utc};
use ring::digest::{SHA256, digest};
use rusqlite::{Connection, OpenFlags, Row, params};
use std::collections::BTreeSet;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

/// The `meta` and `cookies` tables and `cookies_unique_index` as Chromium 158 writes them.
pub const SCHEMA_V24: &str = "\
CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR);
CREATE TABLE cookies(creation_utc INTEGER NOT NULL,host_key TEXT NOT NULL,top_frame_site_key TEXT NOT NULL,name TEXT NOT NULL,value TEXT NOT NULL,encrypted_value BLOB NOT NULL,path TEXT NOT NULL,expires_utc INTEGER NOT NULL,is_secure INTEGER NOT NULL,is_httponly INTEGER NOT NULL,last_access_utc INTEGER NOT NULL,has_expires INTEGER NOT NULL,is_persistent INTEGER NOT NULL,priority INTEGER NOT NULL,samesite INTEGER NOT NULL,source_scheme INTEGER NOT NULL,source_port INTEGER NOT NULL,last_update_utc INTEGER NOT NULL,source_type INTEGER NOT NULL,has_cross_site_ancestor INTEGER NOT NULL);
CREATE UNIQUE INDEX cookies_unique_index ON cookies(host_key, top_frame_site_key, has_cross_site_ancestor, name, path, source_scheme, source_port);
";

/// From this store version on, a decrypted value starts with the SHA-256 of its `host_key`.
const HOST_HASH_VERSION: i64 = 24;
const HOST_HASH_LEN: usize = 32;
/// Chromium counts microseconds from 1601-01-01.
const WINDOWS_EPOCH_OFFSET_MICROS: i64 = 11_644_473_600_000_000;
const STORE: &str = "Cookies";
const PROFILE: &str = "Default";
pub(super) const META_V24: &str =
    "INSERT INTO meta (key, value) VALUES ('version', '24'), ('last_compatible_version', '24');";
const FILLED: [&str; 20] = [
    "creation_utc",
    "host_key",
    "top_frame_site_key",
    "name",
    "value",
    "encrypted_value",
    "path",
    "expires_utc",
    "is_secure",
    "is_httponly",
    "last_access_utc",
    "has_expires",
    "is_persistent",
    "priority",
    "samesite",
    "source_scheme",
    "source_port",
    "last_update_utc",
    "source_type",
    "has_cross_site_ancestor",
];
/// Chromium on Windows keeps the store in `Network/`; on Linux it stays in the profile.
const NETWORK: &str = "Network";

pub struct Keys {
    pub v10: [u8; 16],
    pub v11: Option<[u8; 16]>,
}

#[derive(Debug, thiserror::Error)]
pub enum ChromiumError {
    #[error(
        "keek can't read this Chromium-family cookie store: {0}. Open the browser once so it rewrites the store, and try again."
    )]
    Store(#[from] rusqlite::Error),
    #[error(
        "A cookie for {host} needs the key from the keyring, which keek didn't read. Try the import again."
    )]
    KeyringNeeded { host: String },
    #[error(
        "keek can't decrypt a cookie for {host}: {source}. Unlock the keyring, or open the browser once, and try again."
    )]
    Decrypt { host: String, source: CryptoError },
    #[error("A cookie for {host} uses an encryption keek doesn't know. Update keek and try again.")]
    UnknownEncryption { host: String },
    #[error(
        "A cookie stored for {host} was encrypted for another host, so keek copied nothing. Open the browser once so it rewrites the store, and try again."
    )]
    HostHash { host: String },
    #[error(
        "A cookie for {host} isn't text after decryption, so the keyring key may be wrong. Open the browser once, and try again."
    )]
    NotText { host: String },
    #[error(
        "This Chromium-family cookie store has a column keek doesn't know, {column}, so keek left it unchanged. Update keek and try again."
    )]
    UnknownColumn { column: String },
    #[error(
        "keek can't create the cookie store folder {path}: {source}. Check the folder's permissions, and try again."
    )]
    Create { path: PathBuf, source: io::Error },
    #[error(
        "keek won't use {} in the saved browser profile, because it is a symbolic link and could lead outside it. Forget this Project's saved sign-ins with `keek sign-ins forget`, and sign in again.",
        .path.display()
    )]
    Link { path: PathBuf },
}

/// The profile's cookie store, if it has one.
pub fn store_in(profile: &Path) -> Option<PathBuf> {
    [profile.join(NETWORK).join(STORE), profile.join(STORE)]
        .into_iter()
        .find(|store| store.is_file())
}

pub fn domains(db: &Path, now: DateTime<Utc>) -> Result<Vec<DomainSummary>, ChromiumError> {
    let store = open(db)?;
    let mut statement = store.prepare(
        "SELECT host_key, last_access_utc, has_expires, expires_utc FROM cookies \
         WHERE top_frame_site_key = ''",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                chromium_time(row.get(1)?),
                expiry(row.get(2)?, row.get(3)?),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(summarize(rows, now))
}

pub fn needs_keyring(db: &Path, domains: &BTreeSet<Domain>) -> Result<bool, ChromiumError> {
    Ok(picked_rows(&open(db)?, domains)?
        .iter()
        .any(|row| row.encrypted_value.starts_with(b"v11")))
}

pub fn read_cookies(
    db: &Path,
    domains: &BTreeSet<Domain>,
    keys: &Keys,
) -> Result<Vec<Cookie>, ChromiumError> {
    let store = open(db)?;
    let version = store_version(&store)?;
    picked_rows(&store, domains)?
        .into_iter()
        .map(|row| {
            let value = plaintext(&row, keys, version)?;
            Ok(Cookie {
                value,
                host: row.host,
                name: row.name,
                path: row.path,
                expires: expiry(row.has_expires, row.expires),
                created: chromium_time(row.created),
                last_access: chromium_time(row.last_access),
                secure: row.secure,
                http_only: row.http_only,
                same_site: same_site(row.same_site),
            })
        })
        .collect()
}

/// Writes `cookies` into `<root>/Default/Cookies` with the `--password-store=basic` key, and
/// returns how many it wrote. Each replaces the stored cookie with its host, name and path.
pub fn write_cookies(
    root: &Path,
    cookies: &[Cookie],
    now: DateTime<Utc>,
) -> Result<usize, ChromiumError> {
    let db = Path::new(PROFILE).join(STORE);
    match first_link_in_store(root, &db) {
        Ok(None) => {}
        Ok(Some(path)) => return Err(ChromiumError::Link { path }),
        Err(source) => {
            return Err(ChromiumError::Create {
                path: root.join(db),
                source,
            });
        }
    }
    let mut store = open_or_create(&root.join(PROFILE))?;
    if let Some(column) = unknown_required_column(&store, "cookies", &FILLED)? {
        return Err(ChromiumError::UnknownColumn { column });
    }
    let version = store_version(&store)?;
    let key = crypto::chromium_key(crypto::PEANUTS);
    let transaction = store.transaction()?;
    for cookie in cookies {
        transaction.execute(
            "DELETE FROM cookies WHERE host_key = ?1 AND name = ?2 AND path = ?3 \
             AND top_frame_site_key = ''",
            params![cookie.host, cookie.name, cookie.path],
        )?;
        let mut plain = Vec::new();
        if version >= HOST_HASH_VERSION {
            plain.extend_from_slice(digest(&SHA256, cookie.host.as_bytes()).as_ref());
        }
        plain.extend_from_slice(cookie.value.as_bytes());
        let encrypted_value = [b"v10".as_slice(), &crypto::encrypt(&plain, &key)].concat();
        let (scheme, port) = if cookie.secure { (2, 443) } else { (1, 80) };
        transaction.execute(
            "INSERT INTO cookies (creation_utc, host_key, top_frame_site_key, name, value, \
             encrypted_value, path, expires_utc, is_secure, is_httponly, last_access_utc, \
             has_expires, is_persistent, priority, samesite, source_scheme, source_port, \
             last_update_utc, source_type, has_cross_site_ancestor) \
             VALUES (?1, ?2, '', ?3, '', ?4, ?5, ?6, ?7, ?8, ?9, 1, 1, 1, ?10, ?11, ?12, ?13, 0, 0)",
            params![
                to_chromium_time(cookie.created),
                cookie.host,
                cookie.name,
                encrypted_value,
                cookie.path,
                to_chromium_time(cookie.kept_until(now)),
                cookie.secure,
                cookie.http_only,
                to_chromium_time(cookie.last_access),
                stored_same_site(cookie.same_site),
                scheme,
                port,
                to_chromium_time(now),
            ],
        )?;
    }
    transaction.commit()?;
    Ok(cookies.len())
}

fn open_or_create(profile: &Path) -> Result<Connection, ChromiumError> {
    let db = profile.join(STORE);
    let open_unlinked = |db| {
        Connection::open_with_flags(db, OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW)
    };
    if db.is_file() {
        return Ok(open_unlinked(db)?);
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(profile)
        .map_err(|source| ChromiumError::Create {
            path: profile.to_owned(),
            source,
        })?;
    let store = open_unlinked(db)?;
    store.execute_batch(SCHEMA_V24)?;
    store.execute_batch(META_V24)?;
    Ok(store)
}

fn store_version(store: &Connection) -> Result<i64, ChromiumError> {
    Ok(store
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
            row.get::<_, String>(0)
        })?
        .parse()
        .unwrap_or(0))
}

struct StoredRow {
    host: String,
    name: String,
    value: String,
    encrypted_value: Vec<u8>,
    path: String,
    expires: i64,
    has_expires: bool,
    created: i64,
    last_access: i64,
    secure: bool,
    http_only: bool,
    same_site: i64,
}

impl StoredRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            host: row.get(0)?,
            name: row.get(1)?,
            value: row.get(2)?,
            encrypted_value: row.get(3)?,
            path: row.get(4)?,
            expires: row.get(5)?,
            has_expires: row.get(6)?,
            created: row.get(7)?,
            last_access: row.get(8)?,
            secure: row.get(9)?,
            http_only: row.get(10)?,
            same_site: row.get(11)?,
        })
    }
}

fn open(db: &Path) -> Result<Connection, ChromiumError> {
    Ok(Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

fn picked_rows(
    store: &Connection,
    domains: &BTreeSet<Domain>,
) -> Result<Vec<StoredRow>, ChromiumError> {
    let mut statement = store.prepare(
        "SELECT host_key, name, value, encrypted_value, path, expires_utc, has_expires, \
         creation_utc, last_access_utc, is_secure, is_httponly, samesite \
         FROM cookies WHERE top_frame_site_key = '' ORDER BY host_key, name, path",
    )?;
    let rows = statement
        .query_map([], StoredRow::read)?
        .filter(|row| {
            row.as_ref()
                .map_or(true, |row| domains.contains(&Domain::from_host(&row.host)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn plaintext(row: &StoredRow, keys: &Keys, version: i64) -> Result<String, ChromiumError> {
    if row.encrypted_value.is_empty() {
        return Ok(row.value.clone());
    }
    let host = || row.host.clone();
    let (key, ciphertext) = match row.encrypted_value.split_at_checked(3) {
        Some((b"v10", ciphertext)) => (keys.v10, ciphertext),
        Some((b"v11", ciphertext)) => (
            keys.v11
                .ok_or_else(|| ChromiumError::KeyringNeeded { host: host() })?,
            ciphertext,
        ),
        _ => return Err(ChromiumError::UnknownEncryption { host: host() }),
    };
    let mut plain = crypto::decrypt(ciphertext, &key).map_err(|source| ChromiumError::Decrypt {
        host: host(),
        source,
    })?;
    if version >= HOST_HASH_VERSION {
        let hash = digest(&SHA256, row.host.as_bytes());
        if plain.get(..HOST_HASH_LEN) != Some(hash.as_ref()) {
            return Err(ChromiumError::HostHash { host: host() });
        }
        plain.drain(..HOST_HASH_LEN);
    }
    String::from_utf8(plain).map_err(|_| ChromiumError::NotText { host: host() })
}

fn expiry(has_expires: bool, expires: i64) -> Option<DateTime<Utc>> {
    (has_expires && expires != 0).then(|| chromium_time(expires))
}

fn chromium_time(micros: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_micros(micros.saturating_sub(WINDOWS_EPOCH_OFFSET_MICROS))
        .unwrap_or_default()
}

fn to_chromium_time(time: DateTime<Utc>) -> i64 {
    time.timestamp_micros()
        .saturating_add(WINDOWS_EPOCH_OFFSET_MICROS)
}

fn stored_same_site(same_site: SameSite) -> i64 {
    match same_site {
        SameSite::Unspecified => -1,
        SameSite::None => 0,
        SameSite::Lax => 1,
        SameSite::Strict => 2,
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
