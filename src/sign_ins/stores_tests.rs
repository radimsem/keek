use super::Browser;
use super::Domain;
use super::chromium::{self, Keys, SCHEMA_V24};
use super::cookie::DomainSummary;
use super::crypto::{PEANUTS, chromium_key};
use super::firefox::{self, SCHEMA_V17};
use super::host::HostProfile;
use super::host_tests::SecretTool;
use super::import::{list_domains, read_picked};
use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use ring::digest::{SHA256, digest};
use rusqlite::{Connection, params};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const WINDOWS_EPOCH_OFFSET_MICROS: i64 = 11_644_473_600_000_000;
const LAST_ACCESS_MICROS: i64 = 1_796_000_000_000_000;
/// 2100-01-01, so fixture cookies stay live whatever clock a test reads.
pub(super) const LIVE_EXPIRY_MILLIS: i64 = 4_102_444_800_000;

pub(super) fn encrypted(prefix: &[u8], hashed_host: &str, value: &str, key: &[u8; 16]) -> Vec<u8> {
    let mut plain = digest(&SHA256, hashed_host.as_bytes()).as_ref().to_vec();
    plain.extend_from_slice(value.as_bytes());
    let ciphertext = cbc::Encryptor::<aes::Aes128>::new(key.into(), &[0x20; 16].into())
        .encrypt_padded_vec_mut::<Pkcs7>(&plain);
    [prefix, &ciphertext].concat()
}

pub(super) fn chromium_store(path: &Path) -> Connection {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let store = Connection::open(path).unwrap();
    store.execute_batch(SCHEMA_V24).unwrap();
    store.execute_batch(chromium::META_V24).unwrap();
    store
}

pub(super) struct ChromiumRow<'a> {
    pub host: &'a str,
    pub partition: &'a str,
    pub name: &'a str,
    pub value: &'a str,
    pub encrypted_value: Vec<u8>,
    pub last_access_unix_micros: i64,
}

pub(super) fn insert_chromium(store: &Connection, row: ChromiumRow<'_>) {
    let last_access = row.last_access_unix_micros + WINDOWS_EPOCH_OFFSET_MICROS;
    store
        .execute(
            "INSERT INTO cookies (creation_utc, host_key, top_frame_site_key, name, value, \
             encrypted_value, path, expires_utc, is_secure, is_httponly, last_access_utc, \
             has_expires, is_persistent, priority, samesite, source_scheme, source_port, \
             last_update_utc, source_type, has_cross_site_ancestor) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '/', ?7, 1, 1, ?1, 1, 1, 1, 1, 2, 443, ?1, 0, 0)",
            params![
                last_access,
                row.host,
                row.partition,
                row.name,
                row.value,
                row.encrypted_value,
                LIVE_EXPIRY_MILLIS * 1000 + WINDOWS_EPOCH_OFFSET_MICROS,
            ],
        )
        .unwrap();
}

pub(super) fn firefox_store(path: &Path) -> Connection {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let store = Connection::open(path).unwrap();
    store.execute_batch(SCHEMA_V17).unwrap();
    store
}

pub(super) fn insert_firefox(
    store: &Connection,
    host: &str,
    origin_attributes: &str,
    name: &str,
    value: &str,
) {
    store
        .execute(
            "INSERT INTO moz_cookies (originAttributes, name, value, host, path, expiry, \
             lastAccessed, creationTime, isSecure, isHttpOnly, sameSite, schemeMap, updateTime) \
             VALUES (?1, ?2, ?3, ?4, '/', ?5, ?6, ?6, 1, 1, 1, 2, ?6)",
            params![
                origin_attributes,
                name,
                value,
                host,
                LIVE_EXPIRY_MILLIS,
                LAST_ACCESS_MICROS,
            ],
        )
        .unwrap();
}

pub(super) fn profile(browser: Browser, folder: &Path) -> HostProfile {
    HostProfile {
        browser,
        name: "made-up profile".into(),
        folder: folder.to_owned(),
        default: false,
    }
}

fn picked(names: &[&str]) -> BTreeSet<Domain> {
    names.iter().map(|name| Domain::from_host(name)).collect()
}

fn names_and_counts(domains: &[DomainSummary]) -> Vec<(String, usize)> {
    domains
        .iter()
        .map(|summary| (summary.domain.to_string(), summary.cookies))
        .collect()
}

fn entries(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn chromium_values_lose_the_host_hash_and_a_wrong_hash_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Cookies");
    let store = chromium_store(&path);
    let v10 = chromium_key(PEANUTS);
    let v11 = chromium_key(b"made-up-secret");
    let keys = Keys {
        v10,
        v11: Some(v11),
    };
    for (host, name, value, encrypted_value) in [
        (
            ".claude.ai",
            "a",
            "",
            encrypted(b"v10", ".claude.ai", "made-up-a", &v10),
        ),
        (
            "claude.ai",
            "b",
            "",
            encrypted(b"v11", "claude.ai", "made-up-b", &v11),
        ),
        ("claude.ai", "c", "made-up-plain", Vec::new()),
        (
            "github.com",
            "d",
            "",
            encrypted(b"v10", "github.com", "made-up-d", &v10),
        ),
    ] {
        insert_chromium(
            &store,
            ChromiumRow {
                host,
                partition: "",
                name,
                value,
                encrypted_value,
                last_access_unix_micros: LAST_ACCESS_MICROS,
            },
        );
    }

    let cookies = chromium::read_cookies(&path, &picked(&["claude.ai"]), &keys).unwrap();
    let values: Vec<_> = cookies.iter().map(|cookie| cookie.value.as_str()).collect();
    assert_eq!(values, ["made-up-a", "made-up-b", "made-up-plain"]);
    assert_eq!(cookies[0].host, ".claude.ai");

    insert_chromium(
        &store,
        ChromiumRow {
            host: "claude.ai",
            partition: "",
            name: "e",
            value: "",
            encrypted_value: encrypted(b"v11", "x", "made-up-wrong-host", &v11),
            last_access_unix_micros: LAST_ACCESS_MICROS,
        },
    );
    let error = chromium::read_cookies(&path, &picked(&["claude.ai"]), &keys)
        .unwrap_err()
        .to_string();
    assert!(error.contains("claude.ai"), "{error}");
    assert!(!error.contains("made-up-wrong-host"));
}

#[test]
fn chromium_domains_fold_dotted_and_plain_hosts_with_counts_and_last_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Cookies");
    let store = chromium_store(&path);
    for (host, partition, name, last_access) in [
        (".claude.ai", "", "a", LAST_ACCESS_MICROS),
        (".claude.ai", "", "b", LAST_ACCESS_MICROS + 5_000_000),
        ("claude.ai", "", "c", LAST_ACCESS_MICROS - 5_000_000),
        ("github.com", "https://x.test", "d", LAST_ACCESS_MICROS),
    ] {
        insert_chromium(
            &store,
            ChromiumRow {
                host,
                partition,
                name,
                value: "made-up",
                encrypted_value: Vec::new(),
                last_access_unix_micros: last_access,
            },
        );
    }

    let now = "2026-12-07T10:00:00Z".parse().unwrap();
    let domains = chromium::domains(&path, now).unwrap();
    assert_eq!(names_and_counts(&domains), vec![("claude.ai".into(), 3)]);
    assert_eq!(
        domains[0].last_used.timestamp_micros(),
        LAST_ACCESS_MICROS + 5_000_000
    );
}

#[tokio::test]
async fn firefox_domains_include_cookies_still_in_the_write_ahead_log() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("ab12.default-release");
    fs::create_dir_all(&folder).unwrap();
    let live = Connection::open(folder.join("cookies.sqlite")).unwrap();
    let mode: String = live
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    live.query_row("PRAGMA wal_autocheckpoint = 0", [], |_| Ok(()))
        .unwrap();
    live.execute_batch(SCHEMA_V17).unwrap();
    insert_firefox(&live, ".claude.ai", "", "session", "made-up");

    let runtime = dir.path().join("runtime");
    let domains = list_domains(&profile(Browser::Firefox, &folder), &runtime)
        .await
        .unwrap();
    assert_eq!(names_and_counts(&domains), vec![("claude.ai".into(), 1)]);
    drop(live);
}

#[tokio::test]
async fn listing_domains_leaves_no_copy_of_the_cookie_store_behind() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    let good = dir.path().join("good");
    let store = firefox_store(&good.join("cookies.sqlite"));
    insert_firefox(&store, ".claude.ai", "", "session", "made-up");
    drop(store);
    let corrupt = dir.path().join("corrupt");
    fs::create_dir_all(&corrupt).unwrap();
    fs::write(corrupt.join("cookies.sqlite"), "not a database, made up").unwrap();

    list_domains(&profile(Browser::Firefox, &good), &runtime)
        .await
        .unwrap();
    assert!(entries(&runtime).is_empty());
    list_domains(&profile(Browser::Firefox, &corrupt), &runtime)
        .await
        .unwrap_err();
    assert!(entries(&runtime).is_empty());
}

#[tokio::test]
async fn picked_chromium_cookies_take_the_v11_key_from_the_keyring() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Default");
    let store = chromium_store(&folder.join("Network").join("Cookies"));
    let v11 = chromium_key(b"made-up-keyring-secret");
    insert_chromium(
        &store,
        ChromiumRow {
            host: ".claude.ai",
            partition: "",
            name: "session",
            value: "",
            encrypted_value: encrypted(b"v11", ".claude.ai", "made-up-session", &v11),
            last_access_unix_micros: LAST_ACCESS_MICROS,
        },
    );
    drop(store);

    let runtime = dir.path().join("runtime");
    let runner = SecretTool::answering(Ok("made-up-keyring-secret"));
    let cookies = read_picked(
        &profile(Browser::Chromium, &folder),
        &picked(&["claude.ai"]),
        &runner,
        &runtime,
    )
    .await
    .unwrap();
    assert_eq!(cookies.len(), 1);
    assert_eq!(cookies[0].value, "made-up-session");
    assert!(entries(&runtime).is_empty());
}

#[test]
fn a_firefox_store_older_than_version_17_is_refused_with_its_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cookies.sqlite");
    let store = firefox_store(&path);
    insert_firefox(&store, ".claude.ai", "", "session", "made-up");
    store.execute_batch("PRAGMA user_version = 16").unwrap();
    drop(store);

    let error = firefox::read_cookies(&path, &picked(&["claude.ai"]))
        .unwrap_err()
        .to_string();
    assert!(error.contains("version 16"), "{error}");
    assert!(error.contains("Update Firefox"), "{error}");
    assert!(!error.contains("made-up"), "{error}");
}
