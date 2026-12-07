use super::{Harness, Request, Response};
use crate::sign_ins::{Repository, SignInsRole, words::other_repository_notice};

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
