//! Starts `keek daemon` for `keek mcp`. ADR 0015 says why the daemon runs in its own
//! systemd scope rather than in the cgroup of the coding agent that starts it.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use crate::process::{HostRunner, ProcessRunner};

const SYSTEMD_RUN: &str = "systemd-run";
const SCOPE_FLAGS: [&str; 4] = [
    "--user",
    "--scope",
    "--collect",
    "--description=keek daemon",
];
const PROBE_ARGS: [&str; 6] = ["--user", "--scope", "--collect", "--quiet", "--", "true"];
// A reachable user systemd answers the probe in about 10 ms.
const PROBE_LIMIT: Duration = Duration::from_millis(500);

pub trait DaemonStarter {
    /// Called on every retry while no daemon answers, so one start can see many calls.
    fn start(&mut self) -> impl Future<Output = io::Result<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// A transient scope of the user's systemd instance, outside the caller's cgroup.
    Scope,
    /// A child of `keek mcp`, which dies when the caller's cgroup is stopped.
    Direct,
}

/// A scope keeps the caller's environment, which is how the daemon gets the host's
/// Wayland and Hyprland variables and the decision model's key variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonCommand {
    program: OsString,
    args: Vec<OsString>,
}

impl DaemonCommand {
    #[must_use]
    pub fn new(launch: Launch, executable: &Path) -> Self {
        let daemon = [executable.as_os_str(), OsStr::new("daemon")];
        match launch {
            Launch::Scope => Self {
                program: SYSTEMD_RUN.into(),
                args: SCOPE_FLAGS
                    .iter()
                    .map(OsStr::new)
                    .chain([OsStr::new("--")])
                    .chain(daemon)
                    .map(OsString::from)
                    .collect(),
            },
            Launch::Direct => Self {
                program: executable.into(),
                args: vec!["daemon".into()],
            },
        }
    }

    #[must_use]
    pub fn program(&self) -> &OsStr {
        &self.program
    }

    #[must_use]
    pub fn args(&self) -> &[OsString] {
        &self.args
    }
}

pub trait Spawn {
    type Child: Running;
    fn spawn(&mut self, command: &DaemonCommand, stderr: File) -> io::Result<Self::Child>;
}

pub trait Running {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
}

#[derive(Debug, Default)]
pub struct HostSpawner;

impl Spawn for HostSpawner {
    type Child = tokio::process::Child;

    fn spawn(&mut self, daemon: &DaemonCommand, stderr: File) -> io::Result<Self::Child> {
        let mut command = std::process::Command::new(daemon.program());
        command
            .args(daemon.args())
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .process_group(0);
        tokio::process::Command::from(command).spawn()
    }
}

impl Running for tokio::process::Child {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        tokio::process::Child::try_wait(self)
    }
}

pub struct ProcessStarter<R = HostRunner, S: Spawn = HostSpawner> {
    executable: PathBuf,
    log: PathBuf,
    runner: R,
    spawner: S,
    launch: Option<Launch>,
    child: Option<S::Child>,
}

impl ProcessStarter {
    #[must_use]
    pub fn new(executable: PathBuf, log: PathBuf) -> Self {
        Self::with(executable, log, HostRunner, HostSpawner)
    }
}

impl<R: ProcessRunner, S: Spawn> ProcessStarter<R, S> {
    fn with(executable: PathBuf, log: PathBuf, runner: R, spawner: S) -> Self {
        Self {
            executable,
            log,
            runner,
            spawner,
            launch: None,
            child: None,
        }
    }

    /// Asks once per `keek mcp`, so the fallback is logged once.
    async fn launch(&mut self) -> Launch {
        if let Some(launch) = self.launch {
            return launch;
        }
        let probe = self.runner.output(SYSTEMD_RUN, &PROBE_ARGS, None);
        let reason = match tokio::time::timeout(PROBE_LIMIT, probe).await {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(error.to_string()),
            Err(_) => Some(format!("no answer within {PROBE_LIMIT:?}")),
        };
        let launch = match reason {
            None => Launch::Scope,
            Some(reason) => {
                tracing::warn!(
                    %reason,
                    "Could not reach the user's systemd instance, so the keek daemon starts as a child of this keek mcp and stops if this coding agent's scope stops. Check that `systemctl --user status` answers."
                );
                Launch::Direct
            }
        };
        self.launch = Some(launch);
        launch
    }
}

impl<R: ProcessRunner, S: Spawn> DaemonStarter for ProcessStarter<R, S> {
    async fn start(&mut self) -> io::Result<()> {
        if let Some(child) = &mut self.child {
            match child.try_wait()? {
                // Still starting, so it only needs more time.
                None => return Ok(()),
                // It lost the lock to a daemon that is exiting, so start another.
                Some(status) if status.success() => {}
                Some(status) => {
                    return Err(io::Error::other(format!(
                        "keek daemon exited with {status}"
                    )));
                }
            }
        }
        let launch = self.launch().await;
        // GTK and a panic report a fatal error only on stderr, then exit.
        if let Some(folder) = self.log.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let log = File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.log)?;
        let command = DaemonCommand::new(launch, &self.executable);
        self.child = Some(self.spawner.spawn(&command, log)?);
        Ok(())
    }
}

impl<R, S: Spawn> std::fmt::Debug for ProcessStarter<R, S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProcessStarter")
            .field("executable", &self.executable)
            .field("log", &self.log)
            .field("launch", &self.launch)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "daemon_launch_tests.rs"]
mod tests;
