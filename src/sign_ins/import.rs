use super::chromium::{self, ChromiumError, Keys};
use super::cookie::{Cookie, DomainSummary};
use super::crypto::{PEANUTS, chromium_key};
use super::firefox::{self, FirefoxError};
use super::firefox_profile;
use super::host::{HostProfile, firefox_install_sections};
use super::in_use::{browser_running, firefox_profile_running};
use super::store::StoreError;
use super::words::{link_notice, other_repository_notice};
use super::{Browser, Claim, Domain, Family, ProjectSignIns, Repository};
use crate::process::{ProcessError, ProcessRunner};
use crate::project::PersistPath;
use crate::session_folder::SessionName;
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const KEYRING_SCHEMA: &str = "chrome_libsecret_os_crypt_password_v2";
const COPY_NAME: &str = "cookies";
/// SQLite keeps recent writes of a running browser in these files beside the database.
const SIDE_FILES: [&str; 2] = ["-wal", "-shm"];

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(
        "keek can't copy the cookie store of {} profile {profile}: {source}. Check that the profile still exists, and try again.",
        .browser.name()
    )]
    Copy {
        browser: Browser,
        profile: String,
        source: io::Error,
    },
    #[error(transparent)]
    Chromium(#[from] ChromiumError),
    #[error(transparent)]
    Firefox(#[from] FirefoxError),
    #[error(
        "keek can't read {label} from your keyring: {reason}. Unlock the keyring, or open {} once, and try again.",
        .browser.name()
    )]
    Keyring {
        browser: Browser,
        label: &'static str,
        reason: String,
    },
    #[error("keek stopped reading the cookie store before it finished: {0}. Try again.")]
    Interrupted(#[from] tokio::task::JoinError),
    #[error("Add {path} to persist in the Project Profile to import sign-ins.")]
    NotKept { path: &'static str },
    #[error("{}", running_words(.browser, .context, .project))]
    BrowserRunning {
        browser: Browser,
        context: ImportContext,
        project: String,
    },
    #[error(
        "keek can't tell whether {} is running on this Project's saved sign-ins: {source}. Check the folder's permissions, and try again.",
        .browser.name()
    )]
    RunningCheck { browser: Browser, source: io::Error },
    #[error(
        "{}'s cookie store has a column keek doesn't know, {column}, so keek left it unchanged. Update keek and try again.",
        .browser.name()
    )]
    UnknownColumn { browser: Browser, column: String },
    #[error("{}", other_repository_notice(.project, .repository))]
    OtherRepository {
        project: String,
        repository: Repository,
    },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{}", link_notice(.project, .path))]
    Link { path: PathBuf, project: String },
    #[error(
        "The saved Firefox sign-ins of {project} name the profile {path}, which isn't a folder inside them, so keek wrote nothing. Run `keek sign-ins forget {project}` and sign in again."
    )]
    ProfileOutside { path: String, project: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportContext {
    Session,
    Cli,
}

#[derive(Clone, Debug)]
pub struct ImportRequest {
    pub project: SessionName,
    pub folder: ProjectSignIns,
    pub persist: Vec<PersistPath>,
    pub target: Browser,
    pub source: HostProfile,
    pub domains: BTreeSet<Domain>,
    pub repository: Repository,
    pub context: ImportContext,
    /// The host `HOME`, where Firefox's install sections are read.
    pub home: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Imported {
    pub cookies: usize,
    pub domains: BTreeSet<Domain>,
}

/// Copies the picked cookies from `request.source` into the Project's kept profile of
/// `request.target`, and records the domains. Refuses, writing nothing, when `persist` doesn't
/// keep the target's profile, when another repository filled the sign-ins, or when the target
/// browser runs on them.
pub async fn import(
    request: &ImportRequest,
    runner: &dyn ProcessRunner,
    runtime_dir: &Path,
    now: DateTime<Utc>,
) -> Result<Imported, ImportError> {
    let target = request.target;
    let root = target
        .kept_root(&request.persist)
        .ok_or(ImportError::NotKept {
            path: target.suggested_root(),
        })?;
    let checked = request.clone();
    let checked_root = root.clone();
    let kept = request.folder.kept(&root);
    let checked_kept = kept.clone();
    blocking(move || {
        if let Some(record) = checked.folder.record()?
            && record.repository != checked.repository
        {
            bound(&checked, Claim::OtherRepository(record.repository))?;
        }
        checked.folder.refuse_links(&checked_root)?;
        refuse_running(
            &checked_kept,
            &checked_root,
            target,
            checked.context,
            &checked.project.to_string(),
        )
    })
    .await?;

    let cookies: Vec<Cookie> = read_picked(&request.source, &request.domains, runner, runtime_dir)
        .await?
        .into_iter()
        .filter(|cookie| cookie.is_live(now))
        .collect();
    let domains: BTreeSet<Domain> = cookies
        .iter()
        .map(|cookie| Domain::from_host(&cookie.host))
        .collect();
    let request = request.clone();
    blocking(move || {
        let folder = &request.folder;
        bound(
            &request,
            folder.prepare(&request.repository, &request.persist, now)?,
        )?;
        let written = match target.family() {
            Family::Chromium => chromium::write_cookies(&kept, &cookies, now)
                .map_err(|error| chromium_error(error, &request, &root))?,
            Family::Firefox => {
                let sections = firefox_install_sections(&request.home);
                firefox::write_cookies(&kept, &sections, &cookies, now).map_err(|error| {
                    firefox_error(error, target, &request.project.to_string(), &root)
                })?
            }
        };
        bound(
            &request,
            folder.add_domains(&domains, &request.repository, now)?,
        )?;
        Ok(Imported {
            cookies: written,
            domains,
        })
    })
    .await
}

/// Refuses while `browser` runs on its kept profile root `kept`, kept from `root`. The import and
/// the picker both ask this, so the picker offers Import exactly when the import would go ahead.
/// Blocking.
pub fn refuse_running(
    kept: &Path,
    root: &PersistPath,
    browser: Browser,
    context: ImportContext,
    project: &str,
) -> Result<(), ImportError> {
    let running = |result: io::Result<bool>| match result {
        Ok(false) => Ok(()),
        Ok(true) => Err(ImportError::BrowserRunning {
            browser,
            context,
            project: project.to_owned(),
        }),
        Err(source) => Err(ImportError::RunningCheck { browser, source }),
    };
    running(browser_running(kept, browser))?;
    match browser.family() {
        Family::Chromium => Ok(()),
        Family::Firefox => match firefox_profile::chosen_profile(kept) {
            Ok(Some(profile)) => running(firefox_profile_running(&kept.join(profile))),
            Ok(None) => Ok(()),
            Err(error) => Err(firefox_error(error, browser, project, root)),
        },
    }
}

fn chromium_error(
    error: ChromiumError,
    request: &ImportRequest,
    root: &PersistPath,
) -> ImportError {
    match error {
        ChromiumError::UnknownColumn { column } => ImportError::UnknownColumn {
            browser: request.target,
            column,
        },
        ChromiumError::Link { path } => ImportError::Link {
            path: ProjectSignIns::kept_relative(root).join(path),
            project: request.project.to_string(),
        },
        error @ (ChromiumError::Store(_)
        | ChromiumError::KeyringNeeded { .. }
        | ChromiumError::Decrypt { .. }
        | ChromiumError::UnknownEncryption { .. }
        | ChromiumError::HostHash { .. }
        | ChromiumError::NotText { .. }
        | ChromiumError::Create { .. }) => ImportError::Chromium(error),
    }
}

fn firefox_error(
    error: FirefoxError,
    browser: Browser,
    project: &str,
    root: &PersistPath,
) -> ImportError {
    match error {
        FirefoxError::UnknownColumn { column } => ImportError::UnknownColumn { browser, column },
        FirefoxError::Link { path } => ImportError::Link {
            path: ProjectSignIns::kept_relative(root).join(path),
            project: project.to_owned(),
        },
        FirefoxError::ProfileOutside { path } => ImportError::ProfileOutside {
            path,
            project: project.to_owned(),
        },
        error @ (FirefoxError::Store(_)
        | FirefoxError::Profile { .. }
        | FirefoxError::OldStore { .. }) => ImportError::Firefox(error),
    }
}

fn bound(request: &ImportRequest, claim: Claim) -> Result<(), ImportError> {
    match claim {
        Claim::Bound => Ok(()),
        Claim::OtherRepository(repository) => Err(ImportError::OtherRepository {
            project: request.project.to_string(),
            repository,
        }),
    }
}

fn running_words(browser: &Browser, context: &ImportContext, project: &str) -> String {
    let browser = browser.name();
    match context {
        ImportContext::Session => {
            format!("Close {browser} in this session to import. Take control to close it.")
        }
        ImportContext::Cli => {
            format!("Close {browser} in the running session of {project} to import.")
        }
    }
}

pub async fn list_domains(
    profile: &HostProfile,
    runtime_dir: &Path,
) -> Result<Vec<DomainSummary>, ImportError> {
    let (profile, runtime_dir) = (profile.clone(), runtime_dir.to_owned());
    blocking(move || {
        let copy = StoreCopy::of(&profile, &runtime_dir)?;
        let now = Utc::now();
        match profile.browser.family() {
            Family::Chromium => Ok(chromium::domains(&copy.store, now)?),
            Family::Firefox => Ok(firefox::domains(&copy.store, now)?),
        }
    })
    .await
}

pub async fn read_picked(
    profile: &HostProfile,
    domains: &BTreeSet<Domain>,
    runner: &dyn ProcessRunner,
    runtime_dir: &Path,
) -> Result<Vec<Cookie>, ImportError> {
    let browser = profile.browser;
    let (profile, domains, runtime_dir) =
        (profile.clone(), domains.clone(), runtime_dir.to_owned());
    match browser.family() {
        Family::Firefox => {
            blocking(move || {
                let copy = StoreCopy::of(&profile, &runtime_dir)?;
                Ok(firefox::read_cookies(&copy.store, &domains)?)
            })
            .await
        }
        Family::Chromium => {
            let (copy, domains, needs_keyring) = blocking(move || {
                let copy = StoreCopy::of(&profile, &runtime_dir)?;
                let needs_keyring = chromium::needs_keyring(&copy.store, &domains)?;
                Ok((copy, domains, needs_keyring))
            })
            .await?;
            let v11 = if needs_keyring {
                Some(chromium_key(
                    keyring_secret(runner, browser).await?.as_bytes(),
                ))
            } else {
                None
            };
            blocking(move || {
                let keys = Keys {
                    v10: chromium_key(PEANUTS),
                    v11,
                };
                Ok(chromium::read_cookies(&copy.store, &domains, &keys)?)
            })
            .await
        }
    }
}

pub async fn keyring_secret(
    runner: &dyn ProcessRunner,
    browser: Browser,
) -> Result<String, ImportError> {
    let refused = |reason: &str| ImportError::Keyring {
        browser,
        label: keyring_label(browser),
        reason: reason.to_owned(),
    };
    let Some(application) = browser.keyring_application() else {
        return Err(refused("this browser keeps no cookie key there"));
    };
    let args = [
        "lookup",
        "xdg:schema",
        KEYRING_SCHEMA,
        "application",
        application,
    ];
    // The reasons leave out the process output, which can hold the secret.
    match runner.output("secret-tool", &args, None).await {
        Ok(secret) if !secret.is_empty() => Ok(secret),
        Ok(_) | Err(ProcessError::Failed { .. }) => {
            Err(refused("the keyring has no entry for it, or it is locked"))
        }
        Err(ProcessError::Io { .. }) => Err(refused("secret-tool isn't installed or didn't start")),
        Err(ProcessError::Timeout { .. } | ProcessError::Stalled { .. }) => {
            Err(refused("the keyring didn't answer within 30 seconds"))
        }
    }
}

fn keyring_label(browser: Browser) -> &'static str {
    match browser {
        Browser::Chromium => "Chromium Safe Storage",
        Browser::Chrome => "Chrome Safe Storage",
        Browser::Brave => "Brave Safe Storage",
        Browser::Edge => "Microsoft Edge Safe Storage",
        Browser::Firefox => "a Firefox cookie key",
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ImportError> + Send + 'static,
) -> Result<T, ImportError> {
    tokio::task::spawn_blocking(work).await?
}

/// A private copy of a host cookie store, removed with its folder when dropped.
struct StoreCopy {
    store: PathBuf,
    _folder: TempDir,
}

impl StoreCopy {
    fn of(profile: &HostProfile, runtime_dir: &Path) -> Result<Self, ImportError> {
        Self::copy(profile, runtime_dir).map_err(|source| ImportError::Copy {
            browser: profile.browser,
            profile: profile.name.clone(),
            source,
        })
    }

    fn copy(profile: &HostProfile, runtime_dir: &Path) -> io::Result<Self> {
        let source = match profile.browser.family() {
            Family::Chromium => chromium::store_in(&profile.folder).ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "the profile has no cookie store")
            })?,
            Family::Firefox => profile.folder.join(firefox::STORE),
        };
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(runtime_dir)?;
        let folder = tempfile::Builder::new()
            .prefix("sign-in-")
            .tempdir_in(runtime_dir)?;
        let store = folder.path().join(COPY_NAME);
        fs::copy(&source, &store)?;
        for suffix in SIDE_FILES {
            match fs::copy(with_suffix(&source, suffix), with_suffix(&store, suffix)) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Self {
            store,
            _folder: folder,
        })
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = OsString::from(path);
    path.push(suffix);
    PathBuf::from(path)
}
