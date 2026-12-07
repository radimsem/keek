use super::availability::ImportTarget;
use super::import::ImportContext;
use super::store::StoreError;
use super::{Browser, ProjectSignIns, repository_of};
use crate::paths::Paths;
use crate::process::ProcessRunner;
use crate::project::{Profile, ProfileError, profile_path};
use crate::session_folder::SessionName;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error(
        "keek can't use {project:?} as a Project name, because it isn't one folder name. Pass the Project Profile's file name without .toml."
    )]
    Name { project: String },
    #[error(transparent)]
    Profile(#[from] ProfileError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("Add {path} to persist in the Project Profile to import sign-ins.")]
    NotKept { path: &'static str },
    #[error(
        "Run keek sign-ins import from a worktree of the Project's repository, because keek binds saved sign-ins only into that repository's worktrees."
    )]
    NoRepository,
    #[error(
        "keek doesn't know which browser the sessions of {project} use, so it can't import into it. Make Chromium or Firefox your default browser, then try again."
    )]
    NoBrowser { project: String },
    #[error("keek stopped reading the Project's files before it finished: {0}. Try again.")]
    Interrupted(#[from] tokio::task::JoinError),
}

/// Deletes the Project's saved sign-ins, and says whether there were any.
pub fn forget(paths: &Paths, project: &str) -> Result<String, CliError> {
    let name = project_name(project)?;
    // `remove_dir_all` deletes a symbolic link in the folder, not what it points to.
    Ok(if ProjectSignIns::new(&paths.sign_ins(), &name).forget()? {
        format!("Deleted the saved sign-ins of {name}.")
    } else {
        format!("{name} has no saved sign-ins.")
    })
}

/// Where `keek sign-ins import` writes. Refuses, before any window opens, when the Project has no
/// Project Profile, when `persist` doesn't keep `browser`'s profile, and when the Project has no
/// saved sign-ins yet and `cwd` isn't a worktree to take the repository from.
pub async fn import_target(
    paths: &Paths,
    project: &str,
    browser: Option<Browser>,
    cwd: &Path,
    runner: &dyn ProcessRunner,
) -> Result<ImportTarget, CliError> {
    let name = project_name(project)?;
    let path = profile_path(paths.projects_config(), project);
    let reading = name.to_string();
    let profile = tokio::task::spawn_blocking(move || Profile::read(&reading, &path)).await??;
    let Some(browser) = browser else {
        return Err(CliError::NoBrowser {
            project: name.to_string(),
        });
    };
    let persist = profile.persist_paths();
    if browser.kept_root(&persist).is_none() {
        return Err(CliError::NotKept {
            path: browser.suggested_root(),
        });
    }
    let folder = ProjectSignIns::new(&paths.sign_ins(), &name);
    let reading = folder.clone();
    // Cookies imported into a filled folder reach only worktrees of the repository it records.
    let repository = match tokio::task::spawn_blocking(move || reading.record()).await?? {
        Some(record) => record.repository,
        None => repository_of(runner, cwd)
            .await
            .map_err(|_| CliError::NoRepository)?,
    };
    Ok(ImportTarget {
        project: name,
        folder,
        persist,
        browser,
        repository,
        context: ImportContext::Cli,
    })
}

fn project_name(project: &str) -> Result<SessionName, CliError> {
    project.parse().map_err(|_| CliError::Name {
        project: project.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{forget, import_target};
    use crate::paths::Paths;
    use crate::process::{ProcessError, ProcessFuture, ProcessRunner};
    use crate::revision::GIT_WITHOUT_REPOSITORY_PROGRAMS;
    use crate::sign_ins::import::ImportContext;
    use crate::sign_ins::{Browser, Repository};
    use std::fs;
    use std::path::Path;
    use tempfile::TempDir;

    /// Git in a worktree whose origin is `origin`, or outside any worktree when it is `None`.
    struct Git {
        origin: Option<&'static str>,
    }

    impl ProcessRunner for Git {
        fn output<'a>(
            &'a self,
            program: &'a str,
            args: &'a [&'a str],
            _cwd: Option<&'a Path>,
        ) -> ProcessFuture<'a> {
            assert_eq!(program, "git");
            let args = args.strip_prefix(&GIT_WITHOUT_REPOSITORY_PROGRAMS).unwrap();
            let not_a_worktree = || ProcessError::Failed {
                program: "git".into(),
                message: "not a git repository".into(),
            };
            let result = match (args, self.origin) {
                (["config", "--get", "remote.origin.url"], Some(origin)) => Ok(origin.to_owned()),
                (_, None) => Err(not_a_worktree()),
                _ => panic!("unexpected Git arguments"),
            };
            Box::pin(async move { result })
        }
    }

    const WORKTREE: Git = Git {
        origin: Some("https://example.test/o/app.git"),
    };

    fn root_with_profile(persist: &str) -> (TempDir, Paths) {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::under_root(root.path());
        fs::create_dir_all(paths.projects_config()).unwrap();
        fs::write(
            paths.projects_config().join("app.toml"),
            format!("start = \"true\"\npersist = {persist}\n"),
        )
        .unwrap();
        (root, paths)
    }

    #[tokio::test]
    async fn import_without_the_browser_profile_in_persist_names_the_path() {
        let (_root, paths) = root_with_profile(r#"[".config/Claude"]"#);
        let error = import_target(
            &paths,
            "app",
            Some(Browser::Chromium),
            Path::new("/src/app"),
            &WORKTREE,
        )
        .await
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Add .config/chromium to persist in the Project Profile to import sign-ins."
        );
    }

    #[tokio::test]
    async fn a_new_folder_takes_the_repository_of_the_current_worktree() {
        let (_root, paths) = root_with_profile(r#"[".config/chromium"]"#);
        let target = import_target(
            &paths,
            "app",
            Some(Browser::Chromium),
            Path::new("/src/app"),
            &WORKTREE,
        )
        .await
        .unwrap();
        assert_eq!(
            target.repository,
            Repository::new("https://example.test/o/app.git".into())
        );
        assert_eq!(target.browser, Browser::Chromium);
        assert_eq!(target.context, ImportContext::Cli);
        assert_eq!(target.folder.path(), paths.sign_ins().join("app"));
    }

    #[tokio::test]
    async fn outside_a_worktree_import_says_where_to_run_it() {
        let (_root, paths) = root_with_profile(r#"[".config/chromium"]"#);
        let error = import_target(
            &paths,
            "app",
            Some(Browser::Chromium),
            Path::new("/tmp"),
            &Git { origin: None },
        )
        .await
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Run keek sign-ins import from a worktree of the Project's repository, because keek binds saved sign-ins only into that repository's worktrees."
        );
    }

    #[tokio::test]
    async fn a_filled_folder_keeps_its_repository_wherever_import_runs() {
        let (_root, paths) = root_with_profile(r#"[".config/chromium"]"#);
        let folder = paths.sign_ins().join("app");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("sign-ins.json"),
            r#"{"repository":"https://example.test/o/other.git","last_used":"2026-12-07T10:00:00Z"}"#,
        )
        .unwrap();
        let target = import_target(
            &paths,
            "app",
            Some(Browser::Chromium),
            Path::new("/tmp"),
            &Git { origin: None },
        )
        .await
        .unwrap();
        assert_eq!(
            target.repository.to_string(),
            "https://example.test/o/other.git"
        );
    }

    #[test]
    fn forget_deletes_a_link_in_the_folder_but_not_what_it_points_to() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths::under_root(root.path());
        let outside = root.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("kept"), "made-up").unwrap();
        let folder = paths.sign_ins().join("app/home");
        fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(&outside, folder.join(".config")).unwrap();

        assert_eq!(
            forget(&paths, "app").unwrap(),
            "Deleted the saved sign-ins of app."
        );
        assert!(!paths.sign_ins().join("app").exists());
        assert!(outside.join("kept").exists(), "forget followed the link");
    }
}
