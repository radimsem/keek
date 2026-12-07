use super::{SessionOutcome, SessionSignIns, SignInsRole, for_session, sandbox_args};
use crate::project::PersistPath;
use crate::session_folder::SessionName;
use crate::sign_ins::{Browser, Domain, ProjectSignIns, Repository};
use chrono::{TimeZone, Utc};
use std::path::Path;

fn persist() -> Vec<PersistPath> {
    [".config/chromium", ".local/share/keyrings"]
        .map(|path| PersistPath::parse(path).unwrap())
        .into()
}

fn session(role: SignInsRole) -> SessionSignIns {
    SessionSignIns {
        folder: ProjectSignIns::new(Path::new("/data/sign-ins"), &"app".parse().unwrap()),
        persist: persist(),
        role,
        repository: Repository::new("https://example.test/a.git".into()),
    }
}

#[test]
fn the_writer_binds_each_kept_path_read_write_over_home() {
    let args = sandbox_args(
        &session(SignInsRole::Writer),
        Path::new("/home/test"),
        Path::new("/s"),
        Some(Browser::Chromium),
    );
    for (source, target) in [
        (
            "/data/sign-ins/app/home/.config/chromium",
            "/home/test/.config/chromium",
        ),
        (
            "/data/sign-ins/app/home/.local/share/keyrings",
            "/home/test/.local/share/keyrings",
        ),
    ] {
        assert!(
            args.windows(3)
                .any(|window| window == ["--bind", source, target])
        );
    }
    assert!(args.windows(3).any(|window| window
        == [
            "--ro-bind",
            "/s/browser-flags.conf",
            "/home/test/.config/chromium-flags.conf",
        ]));
}

#[test]
fn a_copy_session_gets_its_kept_paths_read_only_to_copy_into_home() {
    let args = sandbox_args(
        &session(SignInsRole::Copy),
        Path::new("/home/test"),
        Path::new("/s"),
        Some(Browser::Chromium),
    );
    assert!(args.windows(3).any(|window| window
        == [
            "--ro-bind",
            "/data/sign-ins/app/home/.config/chromium",
            "/keek/sign-ins/.config/chromium",
        ]));
    assert!(args.windows(3).any(|window| window
        == [
            "--ro-bind",
            "/s/browser-flags.conf",
            "/home/test/.config/chromium-flags.conf",
        ]));
    assert!(!args.iter().any(|arg| arg == "--bind"));
}

#[test]
fn a_second_running_session_gets_a_copy_and_another_repository_gets_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let project: SessionName = "app".parse().unwrap();
    let repository = Repository::new("https://example.test/a.git".into());
    let fork = Repository::new("https://fork.example.test/a.git".into());
    let now = Utc.with_ymd_and_hms(2026, 12, 7, 12, 0, 0).unwrap();
    let open = |repo, writer_running| {
        for_session(dir.path(), &project, &persist(), repo, writer_running, now).unwrap()
    };
    assert!(matches!(
        open(&repository, false),
        SessionOutcome::Bound(SessionSignIns {
            role: SignInsRole::Writer,
            ..
        })
    ));
    assert!(matches!(
        open(&repository, true),
        SessionOutcome::Bound(SessionSignIns {
            role: SignInsRole::Copy,
            ..
        })
    ));
    assert!(
        matches!(open(&fork, true), SessionOutcome::OtherRepository(first) if first == repository)
    );
}

#[test]
fn the_subject_names_imported_domains_else_the_kept_paths() {
    let dir = tempfile::tempdir().unwrap();
    let project: SessionName = "app".parse().unwrap();
    let repository = Repository::new("https://example.test/a.git".into());
    let now = Utc.with_ymd_and_hms(2026, 12, 7, 12, 0, 0).unwrap();
    let persist = [".config/chromium", ".config/Claude"]
        .map(|path| PersistPath::parse(path).unwrap())
        .to_vec();
    let SessionOutcome::Bound(sign_ins) =
        for_session(dir.path(), &project, &persist, &repository, false, now).unwrap()
    else {
        panic!("the first session did not bind");
    };
    assert_eq!(
        sign_ins.subject().unwrap(),
        ".config/chromium and .config/Claude"
    );
    let domains = ["google.com", "claude.ai", ".anthropic.com"]
        .map(Domain::from_host)
        .into_iter()
        .collect();
    sign_ins
        .folder
        .add_domains(&domains, &repository, now)
        .unwrap();
    assert_eq!(
        sign_ins.subject().unwrap(),
        "anthropic.com, claude.ai, and google.com"
    );
}

#[test]
fn every_flags_file_is_one_persist_refuses() {
    for browser in [
        Browser::Chromium,
        Browser::Chrome,
        Browser::Brave,
        Browser::Edge,
        Browser::Firefox,
    ] {
        if let Some(file) = browser.flags_file() {
            assert!(crate::project::persist::KEEK_HOME_PATHS.contains(&file));
        }
    }
}
