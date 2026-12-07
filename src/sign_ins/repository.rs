use crate::process::{ProcessError, ProcessRunner};
use crate::revision::git;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Repository(String);

impl Repository {
    pub fn new(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Display for Repository {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error(
        "Git could not identify the repository of {worktree}, which saved sign-ins need to know whose they are. Open the session from a git worktree, or remove `persist` from the Project Profile."
    )]
    Unreadable {
        worktree: PathBuf,
        source: ProcessError,
    },
}

pub async fn repository_of(
    runner: &dyn ProcessRunner,
    worktree: &Path,
) -> Result<Repository, RepositoryError> {
    if let Ok(origin) = git(runner, worktree, &["config", "--get", "remote.origin.url"]).await {
        return Ok(Repository::new(without_userinfo(origin)));
    }

    let common_dir = git(
        runner,
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await
    .map_err(|source| RepositoryError::Unreadable {
        worktree: worktree.to_owned(),
        source,
    })?;
    let path = Path::new(&common_dir);
    if path.ends_with(".git")
        && let Some(parent) = path.parent()
    {
        return Ok(Repository::new(parent.to_string_lossy().into_owned()));
    }
    Ok(Repository::new(common_dir))
}

fn without_userinfo(origin: String) -> String {
    let Some((scheme, remainder)) = origin.split_once("://") else {
        return origin;
    };
    let authority = remainder
        .split_once('/')
        .map_or(remainder, |(authority, _)| authority);
    match authority.rfind('@').and_then(|at| remainder.get(at + 1..)) {
        Some(host_and_path) => format!("{scheme}://{host_and_path}"),
        None => origin,
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcessError, ProcessRunner, repository_of};
    use crate::process::ProcessFuture;
    use crate::revision::GIT_WITHOUT_REPOSITORY_PROGRAMS;
    use std::path::Path;

    struct Git {
        origin: Option<&'static str>,
        common_dir: &'static str,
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
            let result = match args {
                ["config", "--get", "remote.origin.url"] => {
                    self.origin.map(str::to_owned).ok_or(ProcessError::Failed {
                        program: "git".into(),
                        message: "origin is missing".into(),
                    })
                }
                ["rev-parse", "--path-format=absolute", "--git-common-dir"] => {
                    Ok(self.common_dir.to_owned())
                }
                _ => panic!("unexpected Git arguments"),
            };
            Box::pin(async move { result })
        }
    }

    #[tokio::test]
    async fn the_repository_is_the_origin_url_without_its_credentials() {
        for (origin, expected) in [
            (
                "https://user:made-up-token@github.com/o/r.git",
                "https://github.com/o/r.git",
            ),
            (
                "ssh://git@example.test:2222/o/r.git",
                "ssh://example.test:2222/o/r.git",
            ),
            ("git@github.com:o/r.git", "git@github.com:o/r.git"),
        ] {
            let runner = Git {
                origin: Some(origin),
                common_dir: "/src/app/.git",
            };
            let repository = repository_of(&runner, Path::new("/src/app")).await.unwrap();
            assert!(repository.to_string() == expected, "expected {expected}");
        }
    }

    #[tokio::test]
    async fn without_an_origin_the_repository_is_the_main_checkout_path() {
        for (common_dir, expected) in [
            ("/src/app/.git", "/src/app"),
            ("/src/bare.git", "/src/bare.git"),
        ] {
            let runner = Git {
                origin: None,
                common_dir,
            };
            let repository = repository_of(&runner, Path::new("/wt/feature"))
                .await
                .unwrap();
            assert_eq!(repository.to_string(), expected);
        }
    }
}
