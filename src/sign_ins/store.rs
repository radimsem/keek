use super::Repository;
use super::links::first_link;
use super::words::link_notice;
use crate::project::PersistPath;
use crate::session_folder::SessionName;
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub const UNUSED_LIMIT: TimeDelta = TimeDelta::days(30);
const RECORD_NAME: &str = "sign-ins.json";
const KEPT_HOME: &str = "home";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Domain(String);

impl Domain {
    pub fn from_host(host: &str) -> Self {
        Self(host.strip_prefix('.').unwrap_or(host).to_lowercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Domain {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SignInsRecord {
    pub repository: Repository,
    #[serde(with = "rfc3339")]
    pub last_used: DateTime<Utc>,
    #[serde(default)]
    pub domains: BTreeSet<Domain>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSignIns {
    path: PathBuf,
    project: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Claim {
    Bound,
    OtherRepository(Repository),
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(
        "Could not create saved sign-ins folder {path}: {source}. Check its parent folder's permissions."
    )]
    Create { path: PathBuf, source: io::Error },
    #[error("Could not read saved sign-ins at {path}: {source}. Check its permissions.")]
    Read { path: PathBuf, source: io::Error },
    #[error(
        "The saved sign-ins record at {path} can't be read ({source}). Run `keek sign-ins forget {project}` to start again."
    )]
    Parse {
        path: PathBuf,
        project: String,
        source: serde_json::Error,
    },
    #[error(
        "Could not save the sign-ins record at {path}: {source}. Check available disk space and folder permissions."
    )]
    Write { path: PathBuf, source: io::Error },
    #[error("Could not delete saved sign-ins folder {path}: {source}. Check its permissions.")]
    Delete { path: PathBuf, source: io::Error },
    #[error("{}", link_notice(.project, .path))]
    Link { path: PathBuf, project: String },
}

impl ProjectSignIns {
    pub fn new(root: &Path, project: &SessionName) -> Self {
        Self {
            path: root.join(project.to_string()),
            project: project.to_string(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kept(&self, path: &PersistPath) -> PathBuf {
        self.path.join(Self::kept_relative(path))
    }

    /// Where `kept` puts `path`, relative to the Project's folder.
    pub fn kept_relative(path: &PersistPath) -> PathBuf {
        Path::new(KEPT_HOME).join(path.as_path())
    }

    /// Refuses a kept `path` with a symbolic link anywhere below the Project's folder, so a
    /// session never binds or writes through a link an earlier session planted.
    pub fn refuse_links(&self, path: &PersistPath) -> Result<(), StoreError> {
        let relative = Self::kept_relative(path);
        match first_link(&self.path, &relative) {
            Ok(None) => Ok(()),
            Ok(Some(path)) => Err(StoreError::Link {
                path,
                project: self.project.clone(),
            }),
            Err(source) => Err(StoreError::Read {
                path: self.path.join(relative),
                source,
            }),
        }
    }

    pub fn record(&self) -> Result<Option<SignInsRecord>, StoreError> {
        let path = self.path.join(RECORD_NAME);
        match fs::read(&path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|source| StoreError::Parse {
                        path,
                        project: self.project.clone(),
                        source,
                    })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(StoreError::Read { path, source }),
        }
    }

    pub fn prepare(
        &self,
        repository: &Repository,
        persist: &[PersistPath],
        now: DateTime<Utc>,
    ) -> Result<Claim, StoreError> {
        if persist.is_empty() {
            return Ok(Claim::Bound);
        }
        let record = self.record_for_use(repository, now)?;
        if &record.repository != repository {
            return Ok(Claim::OtherRepository(record.repository));
        }
        for path in persist {
            self.refuse_links(path)?;
        }
        for path in persist {
            create_private_dir(&self.kept(path))?;
        }
        self.write_record(&record)?;
        Ok(Claim::Bound)
    }

    pub fn add_domains(
        &self,
        domains: &BTreeSet<Domain>,
        repository: &Repository,
        now: DateTime<Utc>,
    ) -> Result<Claim, StoreError> {
        let mut record = self.record_for_use(repository, now)?;
        if &record.repository != repository {
            return Ok(Claim::OtherRepository(record.repository));
        }
        record.domains.extend(domains.iter().cloned());
        create_private_dir(&self.path)?;
        self.write_record(&record)?;
        Ok(Claim::Bound)
    }

    pub fn forget(&self) -> Result<bool, StoreError> {
        match fs::remove_dir_all(&self.path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(source) => Err(StoreError::Delete {
                path: self.path.clone(),
                source,
            }),
        }
    }

    fn record_for_use(
        &self,
        repository: &Repository,
        now: DateTime<Utc>,
    ) -> Result<SignInsRecord, StoreError> {
        let mut record = self.record()?.unwrap_or_else(|| SignInsRecord {
            repository: repository.clone(),
            last_used: now,
            domains: BTreeSet::new(),
        });
        record.last_used = now;
        Ok(record)
    }

    fn write_record(&self, record: &SignInsRecord) -> Result<(), StoreError> {
        let path = self.path.join(RECORD_NAME);
        let failed = |source| StoreError::Write {
            path: path.clone(),
            source,
        };
        let bytes = serde_json::to_vec(record).map_err(|error| failed(io::Error::other(error)))?;
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, bytes).map_err(failed)?;
        fs::rename(&temporary, &path).map_err(failed)
    }
}

fn create_private_dir(path: &Path) -> Result<(), StoreError> {
    DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(path)
        .map_err(|source| StoreError::Create {
            path: path.to_owned(),
            source,
        })
}

pub fn expire(root: &Path, now: DateTime<Utc>) -> Vec<String> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(path = %root.display(), %error, "could not list saved sign-ins");
            return Vec::new();
        }
    };

    let mut deleted = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(path = %root.display(), %error, "could not read saved sign-ins folder entry");
                continue;
            }
        };
        match expire_project(entry, now) {
            Ok(Some(project)) => {
                tracing::info!(project, "deleted saved sign-ins unused for 30 days");
                deleted.push(project);
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not expire saved sign-ins"),
        }
    }
    deleted.sort_unstable();
    deleted
}

fn expire_project(entry: fs::DirEntry, now: DateTime<Utc>) -> Result<Option<String>, StoreError> {
    let folder = ProjectSignIns {
        path: entry.path(),
        project: entry.file_name().to_string_lossy().into_owned(),
    };
    let read_error = |source| StoreError::Read {
        path: folder.path.clone(),
        source,
    };
    let metadata = entry.metadata().map_err(read_error)?;
    if !metadata.is_dir() {
        return Ok(None);
    }
    let record = folder.record().unwrap_or_else(|error| {
        tracing::warn!(%error, "checking saved sign-ins expiry by folder modification time");
        None
    });
    let last_used = match record {
        Some(record) => record.last_used,
        None => metadata.modified().map_err(read_error)?.into(),
    };
    if now - last_used > UNUSED_LIMIT && folder.forget()? {
        return Ok(Some(entry.file_name().to_string_lossy().into_owned()));
    }
    Ok(None)
}

mod rfc3339 {
    use chrono::{DateTime, SecondsFormat, Utc};
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(
        time: &DateTime<Utc>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&time.to_rfc3339_opts(SecondsFormat::AutoSi, true))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<DateTime<Utc>, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
