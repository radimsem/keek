use super::Domain;
use super::cookie::{Cookie, DomainSummary, SameSite, summarize};
use super::crypto::{self, CryptoError};
use chrono::{DateTime, Utc};
use ring::digest::{SHA256, digest};
use rusqlite::{Connection, OpenFlags, Row};
use std::collections::BTreeSet;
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
}

/// The profile's cookie store, if it has one.
pub fn store_in(profile: &Path) -> Option<PathBuf> {
    [profile.join(NETWORK).join(STORE), profile.join(STORE)]
        .into_iter()
        .find(|store| store.is_file())
}

pub fn domains(db: &Path) -> Result<Vec<DomainSummary>, ChromiumError> {
    let store = open(db)?;
    let mut statement = store
        .prepare("SELECT host_key, last_access_utc FROM cookies WHERE top_frame_site_key = ''")?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, chromium_time(row.get(1)?)))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(summarize(rows))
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
    let version: i64 = store
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
            row.get::<_, String>(0)
        })?
        .parse()
        .unwrap_or(0);
    picked_rows(&store, domains)?
        .into_iter()
        .map(|row| {
            let value = plaintext(&row, keys, version)?;
            Ok(Cookie {
                value,
                host: row.host,
                name: row.name,
                path: row.path,
                expires: (row.has_expires && row.expires != 0).then(|| chromium_time(row.expires)),
                created: chromium_time(row.created),
                last_access: chromium_time(row.last_access),
                secure: row.secure,
                http_only: row.http_only,
                same_site: same_site(row.same_site),
            })
        })
        .collect()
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

fn chromium_time(micros: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_micros(micros.saturating_sub(WINDOWS_EPOCH_OFFSET_MICROS))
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
