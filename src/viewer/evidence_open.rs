use crate::ipc::EndedSession;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Video,
    Folder,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    #[error("Couldn't open the video: keek filed none for this session. Use Open folder.")]
    NoVideo,
    #[error(
        "Couldn't open the folder: keek filed no Evidence for this session. Look under ~/Videos/keek for the Project."
    )]
    NoFolder,
    #[error("Couldn't open the video: {file} is no longer in {dir}. Look for it with Open folder.")]
    VideoMoved { file: String, dir: String },
    #[error("Couldn't open the folder: {path} no longer exists. Look for it under {parent}.")]
    FolderMoved { path: String, parent: String },
    #[error(
        "Couldn't open the video: no player is set for MP4. Set one with xdg-mime, or use Open folder."
    )]
    NoPlayer,
    #[error(
        "Couldn't open the folder: no file manager is set for folders. Set one with xdg-mime, or open {path} yourself."
    )]
    NoFileManager { path: String },
    #[error("Couldn't open the video: {reason}. Try Open folder.")]
    VideoLaunch { reason: String },
    #[error("Couldn't open the folder: {reason}. Open {path} from your file manager.")]
    FolderLaunch { reason: String, path: String },
    #[error("Couldn't open the file: keek filed none for this session. Use Open folder.")]
    NoFile,
    #[error("Couldn't open {file}: it is no longer in {dir}. Look for it with Open folder.")]
    FileMoved { file: String, dir: String },
    #[error(
        "Couldn't open {file}: no app is set for {content_type}. Set one with xdg-mime, or use Open folder."
    )]
    NoApp { file: String, content_type: String },
    #[error("Couldn't open {file}: {reason}. Try Open folder.")]
    FileLaunch { file: String, reason: String },
}

pub trait Opener {
    fn open(&self, evidence: Evidence, path: &Path, done: Box<dyn FnOnce(Result<(), OpenError>)>);
}

/// The file Open video or Open folder should launch. Open video takes the Verification
/// Video, or the Raw Recording when the editor made none.
pub fn target(
    ended: &EndedSession,
    evidence: Evidence,
    exists: impl Fn(&Path) -> bool,
) -> Result<PathBuf, OpenError> {
    let path = match evidence {
        Evidence::Video => ended
            .verification
            .as_ref()
            .or(ended.raw.as_ref())
            .ok_or(OpenError::NoVideo)?,
        Evidence::Folder => ended.folder.as_ref().ok_or(OpenError::NoFolder)?,
        // An ended session names no single file besides its videos.
        Evidence::File => return Err(OpenError::NoFile),
    };
    present(evidence, path, exists)?;
    Ok(path.clone())
}

/// `Ok` when `path` still exists, else the error that says where to look.
pub fn present(
    evidence: Evidence,
    path: &Path,
    exists: impl Fn(&Path) -> bool,
) -> Result<(), OpenError> {
    if exists(path) {
        return Ok(());
    }
    let shown = |path: &Path| path.display().to_string();
    let file = file_name(path);
    let dir = path.parent().map(shown).unwrap_or_default();
    Err(match evidence {
        Evidence::Video => OpenError::VideoMoved { file, dir },
        Evidence::Folder => OpenError::FolderMoved {
            path: shown(path),
            parent: dir,
        },
        Evidence::File => OpenError::FileMoved { file, dir },
    })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn content_type(evidence: Evidence, path: &Path) -> String {
    match evidence {
        Evidence::Video | Evidence::File => gtk4::gio::content_type_guess(Some(path), None)
            .0
            .to_string(),
        Evidence::Folder => "inode/directory".into(),
    }
}

pub fn no_app(evidence: Evidence, path: &Path) -> OpenError {
    match evidence {
        Evidence::Video => OpenError::NoPlayer,
        Evidence::Folder => OpenError::NoFileManager {
            path: path.display().to_string(),
        },
        Evidence::File => OpenError::NoApp {
            file: file_name(path),
            content_type: content_type(evidence, path),
        },
    }
}

pub fn launch_failure(evidence: Evidence, path: &Path, reason: &str) -> OpenError {
    let reason = reason.trim().trim_end_matches('.').to_owned();
    match evidence {
        Evidence::Video => OpenError::VideoLaunch { reason },
        Evidence::Folder => OpenError::FolderLaunch {
            reason,
            path: path.display().to_string(),
        },
        Evidence::File => OpenError::FileLaunch {
            file: file_name(path),
            reason,
        },
    }
}

pub fn open(
    ended: &EndedSession,
    evidence: Evidence,
    exists: impl Fn(&Path) -> bool,
    opener: &dyn Opener,
    done: impl FnOnce(Result<(), OpenError>) + 'static,
) {
    match target(ended, evidence, exists) {
        Ok(path) => opener.open(evidence, &path, Box::new(done)),
        Err(error) => done(Err(error)),
    }
}

/// Opens a file Evidence already names, such as a row in the History window.
pub fn open_path(
    evidence: Evidence,
    path: &Path,
    exists: impl Fn(&Path) -> bool,
    opener: &dyn Opener,
    done: impl FnOnce(Result<(), OpenError>) + 'static,
) {
    match present(evidence, path, exists) {
        Ok(()) => opener.open(evidence, path, Box::new(done)),
        Err(error) => done(Err(error)),
    }
}

/// Launches Evidence in the developer's default app straight from the host. A layer-shell
/// parent makes Hyprland raise a protocol error that ends the daemon, and the portal never
/// answers here (`docs/facts.md`).
pub struct DefaultApp;
impl Opener for DefaultApp {
    fn open(&self, evidence: Evidence, path: &Path, done: Box<dyn FnOnce(Result<(), OpenError>)>) {
        use gtk4::gio::{self, prelude::*};
        if gio::AppInfo::default_for_type(&content_type(evidence, path), false).is_none() {
            done(Err(no_app(evidence, path)));
            return;
        }
        let owned = path.to_owned();
        gio::AppInfo::launch_default_for_uri_async(
            &gio::File::for_path(path).uri(),
            None::<&gio::AppLaunchContext>,
            None::<&gio::Cancellable>,
            move |result| {
                done(result.map_err(|error| launch_failure(evidence, &owned, error.message())));
            },
        );
    }
}

#[cfg(test)]
#[path = "evidence_open_tests.rs"]
mod tests;
