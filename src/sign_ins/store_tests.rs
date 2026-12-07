use crate::project::PersistPath;
use crate::sign_ins::{Claim, Domain, ProjectSignIns, Repository, expire};
use chrono::{DateTime, TimeDelta, Utc};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn repo(text: &str) -> Repository {
    Repository::new(text.to_owned())
}

fn p(path: &str) -> PersistPath {
    PersistPath::parse(path).unwrap()
}

fn paths(paths: &[&str]) -> Vec<PersistPath> {
    paths.iter().map(|path| p(path)).collect()
}

fn at(days: i64) -> DateTime<Utc> {
    "2026-12-07T10:00:00Z".parse::<DateTime<Utc>>().unwrap() + TimeDelta::days(days)
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn the_first_fill_creates_a_private_folder_per_kept_path_and_records_the_repository() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    folder
        .prepare(
            &repo("https://example.test/app.git"),
            &paths(&[".config/chromium", ".local/share/keyrings"]),
            at(0),
        )
        .unwrap();
    for path in [
        folder.path().to_owned(),
        folder.kept(&p(".config/chromium")),
        folder.kept(&p(".local/share/keyrings")),
    ] {
        assert_eq!(mode(&path), 0o700, "{}", path.display());
    }
    let record = folder.record().unwrap().unwrap();
    assert_eq!(
        (record.repository, record.last_used),
        (repo("https://example.test/app.git"), at(0))
    );
    assert!(record.domains.is_empty());
}

#[test]
fn a_later_open_moves_last_use_and_keeps_the_recorded_repository_and_domains() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    let repository = repo("https://example.test/app.git");
    let persist = paths(&[".config/chromium"]);
    folder.prepare(&repository, &persist, at(0)).unwrap();
    folder
        .add_domains(
            &BTreeSet::from([Domain::from_host(".Claude.AI")]),
            &repository,
            at(1),
        )
        .unwrap();
    assert_eq!(folder.record().unwrap().unwrap().last_used, at(1));

    folder.prepare(&repository, &persist, at(5)).unwrap();

    let record = folder.record().unwrap().unwrap();
    assert_eq!(record.repository, repository);
    assert_eq!(record.last_used, at(5));
    assert_eq!(
        record
            .domains
            .iter()
            .map(Domain::as_str)
            .collect::<Vec<_>>(),
        ["claude.ai"]
    );
}

#[test]
fn a_folder_filled_from_another_repository_is_not_claimed_and_keeps_its_record() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    let repository = repo("https://example.test/app.git");
    let other = repo("https://example.test/other.git");
    assert_eq!(
        folder
            .prepare(&repository, &paths(&[".config/chromium"]), at(0))
            .unwrap(),
        Claim::Bound
    );
    let record_path = folder.path().join("sign-ins.json");
    let original = fs::read(&record_path).unwrap();

    assert_eq!(
        folder
            .prepare(&other, &paths(&[".local/share/keyrings"]), at(3))
            .unwrap(),
        Claim::OtherRepository(repository)
    );

    assert_eq!(fs::read(record_path).unwrap(), original);
    assert_eq!(folder.record().unwrap().unwrap().last_used, at(0));
    assert!(!folder.kept(&p(".local/share/keyrings")).exists());
}

#[test]
fn expiry_deletes_folders_unused_for_more_than_30_days_and_names_them() {
    let root = tempfile::tempdir().unwrap();
    let repository = repo("https://example.test/app.git");
    for (name, day) in [("old", 0), ("boundary", 1), ("recent", 2)] {
        ProjectSignIns::new(root.path(), &name.parse().unwrap())
            .prepare(&repository, &paths(&[".config/chromium"]), at(day))
            .unwrap();
    }

    assert_eq!(expire(root.path(), at(31)), vec!["old".to_owned()]);
    assert!(!root.path().join("old").exists());
    assert!(root.path().join("boundary").exists());
    assert!(root.path().join("recent").exists());
}

#[test]
fn a_folder_without_a_readable_record_expires_by_its_modified_time() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("old");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("sign-ins.json"), "{").unwrap();
    File::open(&folder)
        .unwrap()
        .set_modified(at(0).into())
        .unwrap();

    assert_eq!(expire(root.path(), at(31)), vec!["old".to_owned()]);
    assert!(!folder.exists());
}

#[test]
fn forget_deletes_the_project_folder_and_reports_a_missing_one() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    folder
        .prepare(
            &repo("https://example.test/app.git"),
            &paths(&[".config/chromium"]),
            at(0),
        )
        .unwrap();

    assert!(folder.forget().unwrap());
    assert!(!folder.path().exists());
    assert!(!folder.forget().unwrap());
}

#[test]
fn domains_from_another_repository_are_not_added() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    let first = repo("https://example.test/app.git");
    folder
        .prepare(&first, &paths(&[".config/chromium"]), at(0))
        .unwrap();

    let claim = folder
        .add_domains(
            &BTreeSet::from([Domain::from_host("claude.ai")]),
            &repo("https://example.test/fork.git"),
            at(1),
        )
        .unwrap();

    assert_eq!(claim, Claim::OtherRepository(first));
    let record = folder.record().unwrap().unwrap();
    assert!(record.domains.is_empty());
    assert_eq!(record.last_used, at(0));
}

#[test]
fn a_kept_path_through_a_symlink_is_refused_before_anything_is_bound() {
    let root = tempfile::tempdir().unwrap();
    let folder = ProjectSignIns::new(root.path(), &"claude-desktop".parse().unwrap());
    let elsewhere = root.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(folder.path().join("home")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.path().join("home/.config")).unwrap();

    let error = folder
        .prepare(
            &repo("https://example.test/app.git"),
            &paths(&[".config/chromium"]),
            at(0),
        )
        .unwrap_err()
        .to_string();

    assert!(error.contains("home/.config"), "{error}");
    assert!(error.contains("symbolic link"), "{error}");
    assert!(
        error.contains("keek sign-ins forget claude-desktop"),
        "{error}"
    );
    assert!(!elsewhere.join("chromium").exists());
}
