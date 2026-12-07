use super::chromium::{self, Keys};
use super::crypto::{PEANUTS, chromium_key};
use super::host_tests::SecretTool;
use super::import::{ImportContext, ImportRequest, Imported, import};
use super::stores_tests::{
    ChromiumRow, chromium_store, encrypted, firefox_store, insert_chromium, insert_firefox, profile,
};
use super::words::other_repository_notice;
use super::{Browser, Domain, ProjectSignIns, Repository};
use crate::project::PersistPath;
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;
use std::path::Path;

fn now() -> DateTime<Utc> {
    "2026-12-07T10:00:00Z".parse().unwrap()
}

fn repository() -> Repository {
    Repository::new("https://example.test/app.git".into())
}

fn picked(name: &str) -> BTreeSet<Domain> {
    BTreeSet::from([Domain::from_host(name)])
}

/// A Firefox source profile with cookies for claude.ai and github.com, and a request to import
/// claude.ai into Chromium kept under `.config/chromium`.
fn request(dir: &Path) -> ImportRequest {
    let source = dir.join("source");
    let store = firefox_store(&source.join("cookies.sqlite"));
    insert_firefox(&store, ".claude.ai", "", "session", "made-up-a");
    insert_firefox(&store, ".github.com", "", "user_session", "made-up-b");
    drop(store);
    let project = "app".parse().unwrap();
    ImportRequest {
        folder: ProjectSignIns::new(&dir.join("sign-ins"), &project),
        project,
        persist: vec![PersistPath::parse(".config/chromium").unwrap()],
        target: Browser::Chromium,
        source: profile(Browser::Firefox, &source),
        domains: picked("claude.ai"),
        repository: repository(),
        context: ImportContext::Session,
        home: dir.join("home"),
    }
}

fn kept_store(request: &ImportRequest) -> std::path::PathBuf {
    request
        .folder
        .kept(&request.persist[0])
        .join("Default/Cookies")
}

async fn run(request: &ImportRequest, runtime: &Path) -> Result<Imported, String> {
    let runner = SecretTool::answering(Err("secret-tool is not expected"));
    import(request, &runner, runtime, now())
        .await
        .map_err(|error| error.to_string())
}

#[tokio::test]
async fn import_writes_the_picked_domains_and_records_them() {
    let dir = tempfile::tempdir().unwrap();
    let request = request(dir.path());

    let imported = run(&request, &dir.path().join("runtime")).await.unwrap();
    assert_eq!(imported.cookies, 1);
    assert_eq!(imported.domains, picked("claude.ai"));

    let keys = Keys {
        v10: chromium_key(PEANUTS),
        v11: None,
    };
    let store = kept_store(&request);
    let claude = chromium::read_cookies(&store, &picked("claude.ai"), &keys).unwrap();
    assert_eq!(claude[0].value, "made-up-a");
    assert!(
        chromium::read_cookies(&store, &picked("github.com"), &keys)
            .unwrap()
            .is_empty()
    );
    let record = request.folder.record().unwrap().unwrap();
    assert_eq!(record.domains, picked("claude.ai"));
    assert_eq!(record.repository, repository());
}

#[tokio::test]
async fn import_refuses_a_profile_persist_does_not_keep_and_a_running_browser() {
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join("runtime");
    let mut request = request(dir.path());

    request.target = Browser::Firefox;
    request.persist = vec![PersistPath::parse(".config/Claude").unwrap()];
    assert_eq!(
        run(&request, &runtime).await.unwrap_err(),
        "Add .config/mozilla/firefox to persist in the Project Profile to import sign-ins."
    );
    assert!(!request.folder.path().exists());

    request.target = Browser::Chromium;
    request.persist = vec![PersistPath::parse(".config/chromium").unwrap()];
    let kept = request.folder.kept(&request.persist[0]);
    std::fs::create_dir_all(&kept).unwrap();
    std::os::unix::fs::symlink("keek-12", kept.join("SingletonLock")).unwrap();
    assert_eq!(
        run(&request, &runtime).await.unwrap_err(),
        "Close Chromium in this session to import. Take control to close it."
    );
    request.context = ImportContext::Cli;
    assert_eq!(
        run(&request, &runtime).await.unwrap_err(),
        "Close Chromium in the running session of app to import."
    );
    assert!(!kept_store(&request).exists());
    assert!(request.folder.record().unwrap().is_none());
}

#[tokio::test]
async fn import_refuses_sign_ins_another_repository_filled_before_asking_the_keyring() {
    let dir = tempfile::tempdir().unwrap();
    let mut request = request(dir.path());
    let source = dir.path().join("chromium/Default");
    let store = chromium_store(&source.join("Cookies"));
    insert_chromium(
        &store,
        ChromiumRow {
            host: ".claude.ai",
            partition: "",
            name: "session",
            value: "",
            encrypted_value: encrypted(
                b"v11",
                ".claude.ai",
                "made-up-a",
                &chromium_key(b"made-up-secret"),
            ),
            last_access_unix_micros: 0,
        },
    );
    drop(store);
    request.source = profile(Browser::Chromium, &source);
    let other = Repository::new("https://example.test/fork.git".into());
    request
        .folder
        .prepare(&other, &request.persist, now())
        .unwrap();

    assert_eq!(
        run(&request, &dir.path().join("runtime"))
            .await
            .unwrap_err(),
        other_repository_notice("app", &other)
    );
    assert!(!kept_store(&request).exists());
    let record = request.folder.record().unwrap().unwrap();
    assert_eq!(record.repository, other);
    assert!(record.domains.is_empty());
}
