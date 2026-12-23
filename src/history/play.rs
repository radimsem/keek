//! Play at: starts mpv at a Check's chapter in the Verification Video.

use std::io::{self, ErrorKind};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::timeline::Millis;
use crate::viewer::evidence_open::{
    Evidence, OpenError, Opener, launch_failure, open_path, present,
};

pub trait Launcher {
    fn spawn(&self, program: &str, args: &[&str]) -> io::Result<()>;
}

/// Starts programs detached from keek: no stdio, and their own process group so closing the
/// History window never signals the player.
pub struct HostLauncher;

impl Launcher for HostLauncher {
    fn spawn(&self, program: &str, args: &[&str]) -> io::Result<()> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        // Waiting on a thread keeps a finished player from lingering as a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayStart {
    Mpv,
    NoMpv,
}

/// # Errors
/// `VideoLaunch` when mpv exists but cannot start. A missing mpv is `Ok(NoMpv)`.
pub fn play_in_mpv(
    launcher: &dyn Launcher,
    video: &Path,
    at: Millis,
) -> Result<PlayStart, OpenError> {
    let start = format!("--start={}.{:03}", at.0 / 1_000, at.0 % 1_000);
    let video_arg = video.to_string_lossy();
    match launcher.spawn("mpv", &[&start, "--", &video_arg]) {
        Ok(()) => Ok(PlayStart::Mpv),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(PlayStart::NoMpv),
        Err(error) => Err(launch_failure(Evidence::Video, video, &error.to_string())),
    }
}

/// Plays `video` from `at` in mpv, or from the start in the default player when mpv is absent.
pub fn play_at(
    video: &Path,
    at: Millis,
    exists: impl Fn(&Path) -> bool,
    launcher: &dyn Launcher,
    opener: &dyn Opener,
    done: impl FnOnce(Result<(), OpenError>) + 'static,
) {
    if let Err(error) = present(Evidence::Video, video, &exists) {
        done(Err(error));
        return;
    }
    match play_in_mpv(launcher, video, at) {
        Ok(PlayStart::Mpv) => done(Ok(())),
        Ok(PlayStart::NoMpv) => open_path(Evidence::Video, video, exists, opener, done),
        Err(error) => done(Err(error)),
    }
}
