use super::import::ImportContext;
use super::words::other_repository_notice;
use super::{Browser, ProjectSignIns, Repository, SessionOutcome, SignInsRole};
use crate::project::PersistPath;
use crate::session_folder::SessionName;

/// Where an import from a running session writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportTarget {
    pub project: SessionName,
    pub folder: ProjectSignIns,
    pub persist: Vec<PersistPath>,
    pub browser: Browser,
    pub repository: Repository,
    pub context: ImportContext,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportBlock {
    NoBrowser,
    NotKept {
        path: String,
    },
    Copy {
        project: String,
    },
    OtherRepository {
        project: String,
        repository: Repository,
    },
}

impl ImportBlock {
    pub fn message(&self) -> String {
        match self {
            Self::NoBrowser => "keek doesn't know this session's browser, so it can't import into it. Make Chromium or Firefox your default browser, then open a new session.".into(),
            Self::NotKept { path } => {
                format!("Add {path} to persist in the Project Profile to import sign-ins.")
            }
            Self::Copy { project } => format!(
                "Another session of {project} holds its saved sign-ins. Import there, or after it ends."
            ),
            Self::OtherRepository {
                project,
                repository,
            } => other_repository_notice(project, repository),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportEntry {
    Open(ImportTarget),
    Blocked(ImportBlock),
}

/// The Session Footer's Import sign-in entry, or `None` when the Project keeps nothing.
pub fn session_entry(
    outcome: Option<&SessionOutcome>,
    project: &SessionName,
    persist: &[PersistPath],
    browser: Option<Browser>,
) -> Option<ImportEntry> {
    if persist.is_empty() {
        return None;
    }
    let sign_ins = match outcome? {
        SessionOutcome::OtherRepository(repository) => {
            return Some(ImportEntry::Blocked(ImportBlock::OtherRepository {
                project: project.to_string(),
                repository: repository.clone(),
            }));
        }
        SessionOutcome::Bound(sign_ins) => sign_ins,
    };
    let block = match (sign_ins.role, browser) {
        (SignInsRole::Copy, _) => ImportBlock::Copy {
            project: project.to_string(),
        },
        (SignInsRole::Writer, None) => ImportBlock::NoBrowser,
        (SignInsRole::Writer, Some(browser)) if browser.kept_root(persist).is_none() => {
            ImportBlock::NotKept {
                path: browser.suggested_root().to_owned(),
            }
        }
        (SignInsRole::Writer, Some(browser)) => {
            return Some(ImportEntry::Open(ImportTarget {
                project: project.clone(),
                folder: sign_ins.folder.clone(),
                persist: persist.to_vec(),
                browser,
                repository: sign_ins.repository.clone(),
                context: ImportContext::Session,
            }));
        }
    };
    Some(ImportEntry::Blocked(block))
}

#[cfg(test)]
mod tests {
    use super::{ImportBlock, ImportEntry, session_entry};
    use crate::project::PersistPath;
    use crate::session_folder::SessionName;
    use crate::sign_ins::import::ImportContext;
    use crate::sign_ins::{
        Browser, ProjectSignIns, Repository, SessionOutcome, SessionSignIns, SignInsRole,
    };
    use std::path::Path;

    fn project() -> SessionName {
        "app".parse().unwrap()
    }

    fn persist(paths: &[&str]) -> Vec<PersistPath> {
        paths
            .iter()
            .map(|path| PersistPath::parse(path).unwrap())
            .collect()
    }

    fn bound(role: SignInsRole, paths: &[&str]) -> SessionOutcome {
        SessionOutcome::Bound(SessionSignIns {
            folder: ProjectSignIns::new(Path::new("/made-up/sign-ins"), &project()),
            persist: persist(paths),
            role,
            repository: Repository::new("https://example.test/o/app.git".into()),
        })
    }

    fn entry(outcome: &SessionOutcome, paths: &[&str], browser: Option<Browser>) -> ImportEntry {
        session_entry(Some(outcome), &project(), &persist(paths), browser).unwrap()
    }

    fn blocked(entry: ImportEntry) -> ImportBlock {
        match entry {
            ImportEntry::Blocked(block) => block,
            ImportEntry::Open(target) => panic!("expected a blocked entry, got {target:?}"),
        }
    }

    #[test]
    fn a_writer_that_keeps_the_browser_profile_can_import() {
        let paths = [".config/chromium", ".local/share/keyrings"];
        let outcome = bound(SignInsRole::Writer, &paths);
        let ImportEntry::Open(target) = entry(&outcome, &paths, Some(Browser::Chromium)) else {
            panic!("a writer keeping .config/chromium should open the picker");
        };
        assert_eq!(target.browser, Browser::Chromium);
        assert_eq!(target.persist, persist(&paths));
        assert_eq!(
            target.repository,
            Repository::new("https://example.test/o/app.git".into())
        );
        assert_eq!(target.context, ImportContext::Session);
    }

    #[test]
    fn a_copy_session_is_blocked_with_the_spec_words() {
        let paths = [".config/chromium"];
        let block = blocked(entry(
            &bound(SignInsRole::Copy, &paths),
            &paths,
            Some(Browser::Chromium),
        ));
        assert_eq!(
            block.message(),
            "Another session of app holds its saved sign-ins. Import there, or after it ends."
        );
    }

    #[test]
    fn firefox_without_its_profile_in_persist_names_the_path_to_add() {
        let paths = [".config/chromium"];
        let block = blocked(entry(
            &bound(SignInsRole::Writer, &paths),
            &paths,
            Some(Browser::Firefox),
        ));
        assert_eq!(
            block,
            ImportBlock::NotKept {
                path: ".config/mozilla/firefox".into()
            }
        );
        assert_eq!(
            block.message(),
            "Add .config/mozilla/firefox to persist in the Project Profile to import sign-ins."
        );
    }

    #[test]
    fn sign_ins_of_another_repository_block_import_with_the_open_notice() {
        let outcome =
            SessionOutcome::OtherRepository(Repository::new("https://example.test/o/r.git".into()));
        let block = blocked(entry(
            &outcome,
            &[".config/chromium"],
            Some(Browser::Chromium),
        ));
        assert_eq!(
            block.message(),
            "This Project's saved sign-ins belong to https://example.test/o/r.git, so this session starts signed out. Run `keek sign-ins forget app` to start them again from this repository."
        );
    }

    #[test]
    fn a_session_without_a_known_browser_is_blocked() {
        let paths = [".config/chromium"];
        let block = blocked(entry(&bound(SignInsRole::Writer, &paths), &paths, None));
        assert_eq!(block, ImportBlock::NoBrowser);
        assert_eq!(
            block.message(),
            "keek doesn't know this session's browser, so it can't import into it. Make Chromium or Firefox your default browser, then open a new session."
        );
    }

    #[test]
    fn a_project_without_persist_has_no_entry() {
        let outcome = bound(SignInsRole::Writer, &[]);
        assert_eq!(
            session_entry(Some(&outcome), &project(), &[], Some(Browser::Chromium)),
            None
        );
    }
}
