use super::host::BROWSERS;
use super::in_use::remove_chromium_singletons;
use super::{Browser, Claim, Family, ProjectSignIns, Repository, store::StoreError, words::list};
use crate::project::PersistPath;
use crate::session_folder::SessionName;
use chrono::{DateTime, Utc};
use std::{ffi::OsString, fs, io, path::Path};

pub const FLAGS: &str = "browser-flags.conf";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInsRole {
    Writer,
    Copy,
}

#[derive(Clone, Debug)]
pub struct SessionSignIns {
    pub folder: ProjectSignIns,
    pub persist: Vec<PersistPath>,
    pub role: SignInsRole,
    pub repository: Repository,
}

impl SessionSignIns {
    /// The imported domains, sorted, or the kept paths when none were imported.
    pub fn subject(&self) -> Result<String, StoreError> {
        let domains = self.folder.record()?.map(|record| record.domains);
        Ok(match domains.filter(|domains| !domains.is_empty()) {
            Some(domains) => list(&domains.iter().map(ToString::to_string).collect::<Vec<_>>()),
            None => self.paths_subject(),
        })
    }

    /// Removes the lock files a killed Chromium left in the Writer's kept profiles, so neither
    /// import nor the next sandbox Chromium takes them for a running one. A Copy session never
    /// touches the kept folder. Blocking.
    pub fn clear_chromium_locks(&self) {
        match self.role {
            SignInsRole::Copy => {}
            SignInsRole::Writer => {
                let roots = BROWSERS
                    .into_iter()
                    .filter(|browser| browser.family() == Family::Chromium)
                    .filter_map(|browser| browser.kept_root(&self.persist));
                for root in roots {
                    if let Err(error) = self.folder.refuse_links(&root) {
                        tracing::warn!(%error, "left Chromium's lock files in place");
                        continue;
                    }
                    if let Err(error) = remove_chromium_singletons(&self.folder.kept(&root)) {
                        tracing::warn!(%error, path = %root, "could not remove Chromium's lock files");
                    }
                }
            }
        }
    }

    pub fn paths_subject(&self) -> String {
        list(
            &self
                .persist
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
        )
    }
}

pub enum SessionOutcome {
    Bound(SessionSignIns),
    OtherRepository(Repository),
}

pub fn for_session(
    root: &Path,
    project: &SessionName,
    persist: &[PersistPath],
    repository: &Repository,
    writer_running: bool,
    now: DateTime<Utc>,
) -> Result<SessionOutcome, StoreError> {
    let folder = ProjectSignIns::new(root, project);
    match folder.prepare(repository, persist, now)? {
        Claim::Bound => {
            let sign_ins = SessionSignIns {
                folder,
                persist: persist.to_vec(),
                role: if writer_running {
                    SignInsRole::Copy
                } else {
                    SignInsRole::Writer
                },
                repository: repository.clone(),
            };
            // Covers a keek that crashed before its Writer finished.
            sign_ins.clear_chromium_locks();
            Ok(SessionOutcome::Bound(sign_ins))
        }
        Claim::OtherRepository(repository) => Ok(SessionOutcome::OtherRepository(repository)),
    }
}

pub fn sandbox_args(
    sign_ins: &SessionSignIns,
    home: &Path,
    session_dir: &Path,
    browser: Option<Browser>,
) -> Vec<OsString> {
    let (bind, target) = match sign_ins.role {
        SignInsRole::Writer => ("--bind", home),
        SignInsRole::Copy => ("--ro-bind", Path::new("/keek/sign-ins")),
    };
    let mut args = Vec::new();
    for path in &sign_ins.persist {
        args.extend([
            OsString::from(bind),
            sign_ins.folder.kept(path).into(),
            target.join(path.as_path()).into(),
        ]);
    }
    if let Some(flags_file) = browser.and_then(Browser::flags_file) {
        args.extend([
            OsString::from("--ro-bind"),
            session_dir.join(FLAGS).into(),
            home.join(flags_file).into(),
        ]);
    }
    args
}

pub fn write_flags(session_dir: &Path) -> io::Result<()> {
    fs::write(session_dir.join(FLAGS), "--password-store=basic\n")
}

#[cfg(test)]
#[path = "binding_tests.rs"]
mod tests;
