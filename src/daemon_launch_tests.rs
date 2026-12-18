use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::sync::Mutex;

use super::*;
use crate::process::{ProcessError, ProcessFuture};

#[derive(Clone, Copy)]
enum UserSystemd {
    Reachable,
    Unreachable,
    Hangs,
}

struct FakeRunner {
    systemd: UserSystemd,
    calls: Mutex<Vec<(String, Vec<String>)>>,
}

impl FakeRunner {
    fn new(systemd: UserSystemd) -> Self {
        Self {
            systemd,
            calls: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<(String, Vec<String>)> {
        self.calls.lock().unwrap().clone()
    }
}

impl ProcessRunner for FakeRunner {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        _cwd: Option<&'a Path>,
    ) -> ProcessFuture<'a> {
        self.calls.lock().unwrap().push((
            program.to_owned(),
            args.iter().map(|arg| (*arg).to_owned()).collect(),
        ));
        let systemd = self.systemd;
        Box::pin(async move {
            match systemd {
                UserSystemd::Reachable => Ok(String::new()),
                UserSystemd::Unreachable => Err(ProcessError::Failed {
                    program: program.into(),
                    message: "Failed to connect to user scope bus".into(),
                }),
                UserSystemd::Hangs => std::future::pending().await,
            }
        })
    }
}

impl ProcessRunner for &FakeRunner {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        cwd: Option<&'a Path>,
    ) -> ProcessFuture<'a> {
        (**self).output(program, args, cwd)
    }
}

/// Each spawned child reports the next scripted status; `None` means still starting.
#[derive(Default)]
struct FakeSpawner {
    spawned: Vec<DaemonCommand>,
    statuses: VecDeque<Option<i32>>,
}

struct FakeChild(Option<i32>);

impl Running for FakeChild {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Ok(self.0.map(|code| ExitStatus::from_raw(code << 8)))
    }
}

impl Spawn for &mut FakeSpawner {
    type Child = FakeChild;

    fn spawn(&mut self, command: &DaemonCommand, _stderr: File) -> io::Result<FakeChild> {
        self.spawned.push(command.clone());
        Ok(FakeChild(self.statuses.pop_front().flatten()))
    }
}

fn args(command: &DaemonCommand) -> Vec<&str> {
    command
        .args()
        .iter()
        .map(|arg| arg.to_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_reachable_user_systemd_starts_the_daemon_in_its_own_scope() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Reachable);
    let mut spawner = FakeSpawner::default();
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    starter.start().await.unwrap();
    drop(starter);

    let [command] = spawner.spawned.as_slice() else {
        panic!("spawned {:?}", spawner.spawned);
    };
    assert_eq!(command.program(), "systemd-run");
    assert_eq!(
        args(command),
        [
            "--user",
            "--scope",
            "--collect",
            "--description=keek daemon",
            "--",
            "/opt/keek",
            "daemon"
        ]
    );
    assert_eq!(
        runner.calls(),
        [(
            "systemd-run".to_owned(),
            ["--user", "--scope", "--collect", "--quiet", "--", "true"]
                .map(str::to_owned)
                .to_vec()
        )]
    );
}

#[tokio::test]
async fn without_a_user_systemd_the_daemon_starts_as_a_direct_child() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Unreachable);
    let mut spawner = FakeSpawner::default();
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    starter.start().await.unwrap();
    drop(starter);

    assert_eq!(
        spawner.spawned,
        [DaemonCommand::new(Launch::Direct, Path::new("/opt/keek"))]
    );
    assert_eq!(spawner.spawned[0].program(), "/opt/keek");
    assert_eq!(args(&spawner.spawned[0]), ["daemon"]);
}

#[tokio::test(start_paused = true)]
async fn a_user_systemd_that_does_not_answer_falls_back_to_a_direct_child() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Hangs);
    let mut spawner = FakeSpawner::default();
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    starter.start().await.unwrap();
    drop(starter);

    assert_eq!(
        spawner.spawned,
        [DaemonCommand::new(Launch::Direct, Path::new("/opt/keek"))]
    );
}

#[tokio::test]
async fn the_user_systemd_is_asked_once_however_often_the_daemon_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Unreachable);
    // Each daemon lost the lock to one that was exiting, which counts as a clean exit.
    let mut spawner = FakeSpawner {
        statuses: [Some(0), Some(0), None].into(),
        ..FakeSpawner::default()
    };
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    for _ in 0..3 {
        starter.start().await.unwrap();
    }
    drop(starter);

    assert_eq!(runner.calls().len(), 1);
    assert_eq!(spawner.spawned.len(), 3);
}

#[tokio::test]
async fn a_daemon_still_starting_is_left_to_finish() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Reachable);
    let mut spawner = FakeSpawner {
        statuses: [None].into(),
        ..FakeSpawner::default()
    };
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    for _ in 0..3 {
        starter.start().await.unwrap();
    }
    drop(starter);

    assert_eq!(spawner.spawned.len(), 1);
}

#[tokio::test]
async fn a_daemon_that_failed_is_reported_and_not_started_again() {
    let dir = tempfile::tempdir().unwrap();
    let runner = FakeRunner::new(UserSystemd::Reachable);
    let mut spawner = FakeSpawner {
        statuses: [Some(1)].into(),
        ..FakeSpawner::default()
    };
    let mut starter = ProcessStarter::with(
        "/opt/keek".into(),
        dir.path().join("daemon.log"),
        &runner,
        &mut spawner,
    );

    starter.start().await.unwrap();
    let error = starter.start().await.unwrap_err();
    drop(starter);

    assert!(error.to_string().contains("exited"), "{error}");
    assert_eq!(spawner.spawned.len(), 1);
}

#[tokio::test]
async fn a_started_daemon_writes_its_stderr_to_the_daemon_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("state/daemon.log");
    // `sh daemon` finds no script named daemon in `/` and says so on stderr.
    let mut starter = ProcessStarter::with(
        "/bin/sh".into(),
        log.clone(),
        FakeRunner::new(UserSystemd::Unreachable),
        HostSpawner,
    );

    starter.start().await.unwrap();
    starter.child.as_mut().unwrap().wait().await.unwrap();

    assert!(std::fs::read_to_string(&log).unwrap().contains("daemon"));
    let mode = std::fs::metadata(&log).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
