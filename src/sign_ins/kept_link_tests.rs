use super::Browser;
use super::import::{ImportContext, ImportError, ImportRequest, refuse_running};
use super::import_tests::{request, run};
use super::in_use::tests::set_lock;
use super::stores_tests::firefox_store;
use crate::project::PersistPath;
use rusqlite::Connection;
use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

/// A request to import into Firefox kept under `.config/mozilla/firefox`, whose kept root holds
/// `profiles_ini`. Returns the request and the kept root.
fn firefox_request(dir: &Path, profiles_ini: &str) -> (ImportRequest, PathBuf) {
    let mut request = request(dir);
    request.target = Browser::Firefox;
    request.persist = vec![PersistPath::parse(".config/mozilla/firefox").unwrap()];
    let kept = request.folder.kept(&request.persist[0]);
    fs::create_dir_all(&kept).unwrap();
    fs::write(kept.join("profiles.ini"), profiles_ini).unwrap();
    (request, kept)
}

fn moz_cookies(db: &Path) -> i64 {
    Connection::open(db)
        .unwrap()
        .query_row("SELECT count(*) FROM moz_cookies", [], |row| row.get(0))
        .unwrap()
}

#[tokio::test]
async fn a_firefox_profile_outside_the_saved_sign_ins_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let outside_path = outside.display();
    for profiles_ini in [
        format!("[Profile0]\nName=a\nIsRelative=0\nPath={outside_path}\nDefault=1\n"),
        "[Profile0]\nName=a\nIsRelative=1\nPath=../../../../../../../outside\nDefault=1\n"
            .to_owned(),
        format!(
            "[Profile0]\nName=a\nIsRelative=1\nPath=a\n\n[Install4F96D1932A9F858E]\nDefault={outside_path}\n"
        ),
    ] {
        let case = tempfile::tempdir_in(dir.path()).unwrap();
        let (request, _) = firefox_request(case.path(), &profiles_ini);

        let error = run(&request, &dir.path().join("runtime"))
            .await
            .unwrap_err();
        assert!(error.contains("isn't a folder inside them"), "{error}");
        assert!(error.contains("keek sign-ins forget app"), "{error}");
        assert!(!outside.join("cookies.sqlite").exists(), "{profiles_ini}");
        assert!(request.folder.record().unwrap().is_none());
    }
}

#[tokio::test]
async fn a_running_firefox_on_a_nested_chosen_profile_blocks_the_import() {
    let dir = tempfile::tempdir().unwrap();
    let (request, kept) = firefox_request(
        dir.path(),
        "[Profile0]\nName=a\nIsRelative=1\nPath=Profiles/a.default\nDefault=1\n",
    );
    let profile = kept.join("Profiles/a.default");
    fs::create_dir_all(&profile).unwrap();
    let parentlock = File::create(profile.join(".parentlock")).unwrap();
    set_lock(&parentlock, libc::F_WRLCK as libc::c_short);

    assert_eq!(
        run(&request, &dir.path().join("runtime"))
            .await
            .unwrap_err(),
        "Close Firefox in this session to import. Take control to close it."
    );
    assert!(!profile.join("cookies.sqlite").exists());
}

#[test]
fn the_shared_running_check_sees_firefox_on_a_nested_chosen_profile() {
    let dir = tempfile::tempdir().unwrap();
    let (request, kept) = firefox_request(
        dir.path(),
        "[Profile0]\nName=a\nIsRelative=1\nPath=Profiles/a.default\nDefault=1\n",
    );
    let profile = kept.join("Profiles/a.default");
    fs::create_dir_all(&profile).unwrap();
    let parentlock = File::create(profile.join(".parentlock")).unwrap();
    let check = || {
        refuse_running(
            &kept,
            &request.persist[0],
            Browser::Firefox,
            ImportContext::Cli,
            "app",
        )
    };
    assert!(check().is_ok());

    set_lock(&parentlock, libc::F_WRLCK as libc::c_short);

    assert!(matches!(
        check(),
        Err(ImportError::BrowserRunning {
            browser: Browser::Firefox,
            ..
        })
    ));
}

#[tokio::test]
async fn a_symlinked_firefox_cookie_store_is_refused_and_its_target_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let (request, kept) = firefox_request(
        dir.path(),
        "[Profile0]\nName=a\nIsRelative=1\nPath=a.default-release\nDefault=1\n",
    );
    let target = dir.path().join("elsewhere/cookies.sqlite");
    drop(firefox_store(&target));
    fs::create_dir_all(kept.join("a.default-release")).unwrap();
    symlink(&target, kept.join("a.default-release/cookies.sqlite")).unwrap();

    let error = run(&request, &dir.path().join("runtime"))
        .await
        .unwrap_err();
    assert!(
        error.contains("home/.config/mozilla/firefox/a.default-release/cookies.sqlite"),
        "{error}"
    );
    assert!(error.contains("symbolic link"), "{error}");
    assert_eq!(moz_cookies(&target), 0);
}

#[tokio::test]
async fn a_symlinked_chromium_profile_folder_is_refused_and_its_target_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let request = request(dir.path());
    let kept = request.folder.kept(&request.persist[0]);
    fs::create_dir_all(&kept).unwrap();
    let target = dir.path().join("elsewhere");
    fs::create_dir_all(&target).unwrap();
    symlink(&target, kept.join("Default")).unwrap();

    let error = run(&request, &dir.path().join("runtime"))
        .await
        .unwrap_err();
    assert!(error.contains("home/.config/chromium/Default"), "{error}");
    assert!(error.contains("symbolic link"), "{error}");
    assert!(!target.join("Cookies").exists());
    assert!(fs::read_dir(&target).unwrap().next().is_none());
}
