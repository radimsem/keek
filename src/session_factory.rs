#[path = "session_startup.rs"]
mod startup;

use crate::driver::{CuaDriver, Driver, DriverError, DriverFuture};
use crate::process::ProcessRunner;
use crate::session::{DriverFactory, Mounts, Opening, SessionError};
use crate::session_folder::SessionFolder;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct SandboxFactory {
    pub driver: PathBuf,
    pub runner: Arc<dyn ProcessRunner>,
    pub compositor: Arc<dyn crate::compositor::Compositor>,
    pub projects_cache: PathBuf,
    pub trees: PathBuf,
    pub toolchains: PathBuf,
    pub mise: Arc<dyn crate::toolchain::Mise>,
    pub prepare: PathBuf,
}
impl DriverFactory for SandboxFactory {
    fn prepare<'a>(
        &'a self,
        folder: &'a SessionFolder,
        opening: &'a Opening,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Mounts, SessionError>> + Send + 'a>,
    > {
        Box::pin(crate::session_project::prepare(self, folder, opening))
    }
    fn prepare_project<'a>(
        &'a self,
        prep: &'a crate::project_prepare::ProjectPrep,
    ) -> crate::project_prepare::PrepareFuture<'a> {
        Box::pin(crate::project_prepare::prepare(self, prep))
    }
    fn open<'a>(
        &'a self,
        folder: &'a SessionFolder,
        opening: &'a Opening,
        mounts: &'a Mounts,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Box<dyn Driver>, SessionError>> + Send + 'a>,
    > {
        Box::pin(async move {
            let placement = opening.placement.clone();
            let mut spec = crate::session_project::spec(self, folder, opening).await?;
            spec.layer = mounts.layer.clone();
            spec.tree = mounts.tree.clone();
            spec.toolchains = mounts.toolchains.clone();
            let mut command = tokio::task::spawn_blocking(move || spec.command())
                .await
                .map_err(|e| {
                    SessionError::Refused(format!(
                        "Cannot prepare the Agent Session command: {e}. Open again."
                    ))
                })??;
            let events = self
                .compositor
                .window_events()
                .await
                .map_err(|e| SessionError::Refused(e.to_string()))?;
            // PDEATHSIG follows the spawning thread, so spawn on the runtime, never in spawn_blocking.
            let mut child = command.spawn().map_err(SessionError::SpawnPasta)?;
            let reader = child.stdout.take().ok_or_else(|| {
                SessionError::Refused("Cua Driver has no stdout. Check the sandbox command.".into())
            })?;
            let writer = child.stdin.take().ok_or_else(|| {
                SessionError::Refused("Cua Driver has no stdin. Check the sandbox command.".into())
            })?;
            let connected =
                tokio::time::timeout(Duration::from_secs(30), CuaDriver::connect(reader, writer))
                    .await;
            let driver = match connected {
                Ok(Ok(driver)) => driver,
                other => {
                    let _ = child.kill().await;
                    let reason = match other {
                        Ok(Err(e)) => e.to_string(),
                        Err(_) => "Cua Driver did not answer within 30 s. Open again.".into(),
                        Ok(Ok(_)) => String::new(),
                    };
                    return Err(startup::startup_refusal(folder.root(), &reason).await);
                }
            };
            let mut sandbox = SandboxDriver {
                driver,
                child,
                window: None,
                guard: None,
            };
            if let Err(error) = check_plugin(folder, self.runner.as_ref()).await {
                let _ = sandbox.close().await;
                return Err(error);
            }
            let mut window_pid = None;
            let placement_result = async {
                let pid = sandbox.child.id().ok_or_else(|| SessionError::Refused("The sandbox stopped before the Session Window appeared. Open again.".into()))?;
                let pid = match connection_pid(pid).await {
                    Ok(pid) => Some(crate::compositor::WindowPid(pid)),
                    Err(error) => {
                        tracing::warn!(%error, "Session Window pid is unknown; matching a new window by address");
                        None
                    }
                };
                window_pid = pid;
                self.compositor.place_window(pid, placement, events).await.map_err(|e| SessionError::Refused(e.to_string()))
            }.await;
            match placement_result {
                Ok(address) => sandbox.window = Some(address),
                Err(error) => {
                    let _ = sandbox.close().await;
                    return Err(error);
                }
            }
            let cover = tokio::select! {
                result = startup::wait_for_cover(
                    folder.root(),
                    Duration::from_secs(20),
                    Duration::from_millis(50),
                ) => result,
                _ = sandbox.child.wait() => Err(startup::startup_refusal(
                    folder.root(),
                    "The sandbox stopped before the desktop was ready. Open again.",
                )
                .await),
            };
            if let Err(error) = cover {
                let _ = sandbox.close().await;
                return Err(error);
            }
            if let (Some(pid), Some(address), Some(sandbox_pid)) =
                (window_pid, sandbox.window.as_ref(), sandbox.child.id())
            {
                let events = self.compositor.takeover_events().await.unwrap_or_else(|error| {
                    tracing::warn!(%error, "Cannot subscribe to host windows; the guard will poll");
                    None
                });
                sandbox.guard = Some(crate::window_guard::Guard::spawn(
                    self.compositor.clone(),
                    self.runner.clone(),
                    events,
                    pid,
                    address.clone(),
                    sandbox_pid,
                ));
            } else if window_pid.is_none() {
                tracing::warn!("Session Window pid is unknown; the host window guard is off");
            }
            Ok(Box::new(sandbox) as Box<dyn Driver>)
        })
    }
}
async fn connection_pid(pid: u32) -> Result<u32, SessionError> {
    tokio::task::spawn_blocking(move || {
        let tasks = std::path::PathBuf::from(format!("/proc/{pid}/task"));
        for task in std::fs::read_dir(tasks)? {
            let children = std::fs::read_to_string(task?.path().join("children"))?;
            if let Some(child) = children
                .split_whitespace()
                .next()
                .and_then(|p| p.parse().ok())
            {
                return Ok(child);
            }
        }
        Err(SessionError::Refused(
            "Cannot find the Session Window process. Open again.".into(),
        ))
    })
    .await
    .map_err(|e| {
        SessionError::Refused(format!(
            "Cannot find the Session Window pid: {e}. Open again."
        ))
    })?
}
const PLUGIN_WAIT: Duration = Duration::from_secs(5);
const PLUGIN_POLL: Duration = Duration::from_millis(100);

enum PluginList {
    Loaded,
    Absent,
    Unreadable,
}

fn classify_plugins(bytes: &[u8]) -> PluginList {
    let Ok(Value::Array(entries)) = serde_json::from_slice::<Value>(bytes) else {
        return PluginList::Unreadable;
    };
    if entries
        .iter()
        .any(|entry| entry.get("name").and_then(Value::as_str) == Some("cua-hyprland-plugin"))
    {
        PluginList::Loaded
    } else {
        PluginList::Absent
    }
}

async fn check_plugin(
    folder: &SessionFolder,
    runner: &dyn ProcessRunner,
) -> Result<(), SessionError> {
    check_plugin_within(
        folder,
        runner,
        &crate::clock::MonotonicClock,
        tokio::time::sleep,
        PLUGIN_WAIT,
        PLUGIN_POLL,
    )
    .await
}

async fn check_plugin_within<C, F, Fut>(
    folder: &SessionFolder,
    runner: &dyn ProcessRunner,
    clock: &C,
    mut sleep: F,
    limit: Duration,
    poll: Duration,
) -> Result<(), SessionError>
where
    C: crate::clock::Clock,
    F: FnMut(Duration) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let version_folder = folder.clone();
    let version = tokio::task::spawn_blocking(move || {
        crate::session_folder::read_sandbox_file(
            &version_folder.root().join("hyprland-version.json"),
            None,
        )
        .map_err(|error| {
            SessionError::Refused(format!(
                "Cannot read hyprland-version.json: {error}. Open again."
            ))
        })
    })
    .await
    .map_err(|e| SessionError::Refused(e.to_string()))??;
    let start = clock.now();
    let status = loop {
        let plugins_folder = folder.clone();
        let plugins = tokio::task::spawn_blocking(move || {
            crate::session_folder::read_sandbox_file(
                &plugins_folder.root().join("plugins.json"),
                None,
            )
            .map_err(|error| {
                SessionError::Refused(format!("Cannot read plugins.json: {error}. Open again."))
            })
        })
        .await
        .map_err(|e| SessionError::Refused(e.to_string()))??;
        let status = classify_plugins(&plugins);
        if matches!(status, PluginList::Loaded) {
            return Ok(());
        }
        let elapsed = clock.now().saturating_duration_since(start);
        if elapsed >= limit {
            break status;
        }
        sleep(poll.min(limit.saturating_sub(elapsed))).await;
    };
    match status {
        PluginList::Loaded => Ok(()),
        PluginList::Unreadable => Err(SessionError::Refused(
            "Agent Session refused because the Hyprland plugin list could not be read. Retry open_session.".into(),
        )),
        PluginList::Absent => {
            let version = serde_json::from_slice::<Value>(&version)
                .ok()
                .and_then(|value| {
                    value
                        .get("version")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "unknown".into());
            let package = runner
                .output("pacman", &["-Q", "cua-hyprland-plugin"], None)
                .await
                .unwrap_or_else(|e| e.to_string());
            Err(SessionError::Refused(format!(
                "Agent Session refused because cua-hyprland-plugin did not load. Hyprland: {version}; plugin package: {package}. Install matching Hyprland and plugin packages, then retry."
            )))
        }
    }
}

struct SandboxDriver {
    guard: Option<crate::window_guard::Guard>,
    window: Option<crate::compositor::WindowAddress>,
    driver: CuaDriver,
    child: tokio::process::Child,
}
impl Driver for SandboxDriver {
    fn end_cause(&self) -> Option<crate::checklist::IncompleteReason> {
        self.guard
            .as_ref()
            .and_then(crate::window_guard::Guard::cause)
    }
    fn ended(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        self.driver.ended()
    }
    fn session_window(&self) -> Option<crate::compositor::WindowAddress> {
        self.window.clone()
    }
    fn list_tools(&mut self) -> DriverFuture<'_, Vec<rmcp::model::Tool>> {
        self.driver.list_tools()
    }
    fn call_tool<'a>(&'a mut self, name: &'a str, args: Value) -> DriverFuture<'a, Value> {
        self.driver.call_tool(name, args)
    }
    fn close(&mut self) -> DriverFuture<'_, ()> {
        self.guard.take();
        Box::pin(async move {
            match tokio::time::timeout(Duration::from_secs(30), async {
                let close = self.driver.close().await;
                self.child
                    .wait()
                    .await
                    .map_err(|error| DriverError::Close(error.to_string()))?;
                close
            })
            .await
            {
                Ok(result) => result,
                Err(_) => {
                    self.child
                        .kill()
                        .await
                        .map_err(|error| DriverError::Close(error.to_string()))?;
                    Err(DriverError::Close("timed out after 30 s".into()))
                }
            }
        })
    }
}

#[cfg(test)]
#[path = "session_factory_plugin_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session_factory_guard_tests.rs"]
mod guard_tests;
