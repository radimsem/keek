use super::{Harness, Request, Response};
use crate::sign_ins::{
    Repository, SignInsRole,
    words::{VERIFIER_NOTICE, copy_notice, evidence_line, other_repository_notice},
};

fn with_persist() -> Harness {
    let harness = Harness::new(2);
    std::fs::write(
        harness.directory.path().join("config/app.toml"),
        "start = \"true\"\npersist = [\".config/chromium\"]\n",
    )
    .unwrap();
    harness
}

#[tokio::test]
async fn the_first_session_of_a_project_writes_and_a_concurrent_one_gets_a_copy() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    let copy = harness.open(harness.worktree("another-worktree/a")).await;
    assert_eq!(
        *harness.controls.roles.lock().unwrap(),
        [Some(SignInsRole::Writer), Some(SignInsRole::Copy)]
    );
    harness.finish(copy).await;
    harness.finish(writer).await;
}

#[tokio::test]
async fn another_project_writer_does_not_make_this_project_a_copy() {
    let mut harness = with_persist();
    std::fs::copy(
        harness.directory.path().join("config/app.toml"),
        harness.directory.path().join("config/other.toml"),
    )
    .unwrap();
    let response = harness
        .request(Request::OpenSession {
            project: "other".into(),
            worktree: harness.worktree("b"),
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await;
    let Response::Opened { session: other, .. } = response else {
        panic!("other project failed to open: {response:?}");
    };
    let app = harness.open(harness.worktree("a")).await;
    assert_eq!(
        *harness.controls.roles.lock().unwrap(),
        [Some(SignInsRole::Writer), Some(SignInsRole::Writer)]
    );
    harness.finish(app).await;
    harness.finish(other).await;
}

#[tokio::test]
async fn after_the_writer_closes_the_next_session_writes() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    harness.finish(writer).await;
    let next = harness.open(harness.worktree("another-worktree/a")).await;
    assert_eq!(
        *harness.controls.roles.lock().unwrap(),
        [Some(SignInsRole::Writer), Some(SignInsRole::Writer)]
    );
    harness.finish(next).await;
}

#[tokio::test]
async fn a_project_without_persist_leaves_no_sign_ins_folder() {
    let mut harness = Harness::new(1);
    let session = harness.open(harness.worktree("a")).await;
    harness.finish(session).await;
    assert!(!harness.directory.path().join("sign-ins").exists());
    assert_eq!(*harness.controls.roles.lock().unwrap(), [None]);
}

#[tokio::test]
async fn a_session_from_another_repository_opens_signed_out_and_says_why() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    harness.finish(writer).await;
    let response = harness
        .request(Request::OpenSession {
            project: "app".into(),
            worktree: harness.worktree("fork-a"),
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await;
    let Response::Opened {
        session, warnings, ..
    } = response
    else {
        panic!("the other repository could not open a session");
    };
    let repository = Repository::new("https://example.test/a.git".into());
    assert!(warnings.contains(&other_repository_notice("app", &repository)));
    assert_eq!(
        *harness.controls.roles.lock().unwrap(),
        [Some(SignInsRole::Writer), None]
    );
    harness.finish(session).await;
}

async fn open_warnings(
    harness: &mut Harness,
    worktree: &str,
) -> (crate::session_folder::SessionName, Vec<String>) {
    let worktree = harness.worktree(worktree);
    let response = harness
        .request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await;
    let Response::Opened {
        session, warnings, ..
    } = response
    else {
        panic!("open failed: {response:?}");
    };
    (session, warnings)
}

#[tokio::test]
async fn a_bound_session_warns_its_verifier_about_the_real_account() {
    let mut harness = with_persist();
    let (writer, warnings) = open_warnings(&mut harness, "a").await;
    assert!(warnings.contains(&VERIFIER_NOTICE.to_owned()));
    assert!(!warnings.contains(&copy_notice("app")));
    harness.finish(writer).await;
}

#[tokio::test]
async fn a_copy_session_is_told_its_sign_in_changes_are_not_kept() {
    let mut harness = with_persist();
    let (writer, _) = open_warnings(&mut harness, "a").await;
    let (copy, warnings) = open_warnings(&mut harness, "another-worktree/a").await;
    assert!(warnings.contains(&VERIFIER_NOTICE.to_owned()));
    assert!(warnings.contains(&copy_notice("app")));
    harness.finish(copy).await;
    harness.finish(writer).await;
}

#[tokio::test]
async fn a_session_without_persist_gets_no_sign_ins_notice() {
    let mut harness = Harness::new(1);
    let (session, warnings) = open_warnings(&mut harness, "a").await;
    assert!(!warnings.contains(&VERIFIER_NOTICE.to_owned()));
    harness.finish(session).await;
}

#[tokio::test]
async fn the_closed_session_files_a_report_that_names_the_kept_paths() {
    let mut harness = with_persist();
    let (session, _) = open_warnings(&mut harness, "a").await;
    let Response::Closed(value) = harness.finish(session).await else {
        panic!("the session did not close");
    };
    let report = std::fs::read_to_string(value["evidence"]["report"].as_str().unwrap()).unwrap();
    assert!(
        report
            .trim_end()
            .ends_with(&evidence_line(".config/chromium")),
        "{report}"
    );
}

const SINGLETONS: [&str; 3] = ["SingletonLock", "SingletonSocket", "SingletonCookie"];

fn kept_chromium(harness: &Harness) -> std::path::PathBuf {
    harness
        .directory
        .path()
        .join("sign-ins/app/home/.config/chromium")
}

fn present(path: &std::path::Path) -> bool {
    path.symlink_metadata().is_ok()
}

#[tokio::test]
async fn a_finished_writer_leaves_no_chromium_lock_in_its_kept_profile() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    let kept = kept_chromium(&harness);
    let target = harness.directory.path().join("socket-target");
    std::fs::write(&target, "made-up").unwrap();
    std::os::unix::fs::symlink("keek-12", kept.join("SingletonLock")).unwrap();
    std::os::unix::fs::symlink(&target, kept.join("SingletonSocket")).unwrap();
    std::os::unix::fs::symlink("4242", kept.join("SingletonCookie")).unwrap();

    harness.finish(writer).await;

    for name in SINGLETONS {
        assert!(!present(&kept.join(name)), "{name} is still there");
    }
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "made-up");
}

#[tokio::test]
async fn a_writer_stopped_from_the_bar_leaves_no_chromium_locks() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    let kept = kept_chromium(&harness);
    for name in SINGLETONS {
        std::os::unix::fs::symlink("keek-12", kept.join(name)).unwrap();
    }

    let response = harness
        .request(Request::StopSession { n: 1, id: writer })
        .await;
    assert_eq!(response, Response::Accepted);
    let finished = harness.registry.tasks.join_next().await.unwrap().unwrap();
    harness.registry.finished(finished).await;

    for name in SINGLETONS {
        assert!(!present(&kept.join(name)), "{name} is still there");
    }
}

#[tokio::test]
async fn a_new_writer_clears_the_chromium_lock_a_crashed_keek_left() {
    let mut harness = with_persist();
    let kept = kept_chromium(&harness);
    std::fs::create_dir_all(&kept).unwrap();
    std::os::unix::fs::symlink("keek-12", kept.join("SingletonLock")).unwrap();

    let writer = harness.open(harness.worktree("a")).await;

    assert!(!present(&kept.join("SingletonLock")));
    harness.finish(writer).await;
}

#[tokio::test]
async fn a_copy_session_leaves_the_kept_chromium_lock_alone() {
    let mut harness = with_persist();
    let writer = harness.open(harness.worktree("a")).await;
    let copy = harness.open(harness.worktree("another-worktree/a")).await;
    let lock = kept_chromium(&harness).join("SingletonLock");
    std::os::unix::fs::symlink("keek-12", &lock).unwrap();

    harness.finish(copy).await;

    assert!(present(&lock));
    harness.finish(writer).await;
}
