mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use common::{FAKE_HYPRLAND_SIGNATURE, FAKE_WAYLAND_DISPLAY, IDLE_LIMIT_MS, TestEnv};
use rmcp::ServiceExt;
use rmcp::transport::TokioChildProcess;
use tokio::process::Command;

/// Stops the throwaway agent scope even when an assertion fails first.
struct AgentScope(String);

impl Drop for AgentScope {
    fn drop(&mut self) {
        // After a passing run the scope is already gone, so systemctl's refusal is expected.
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "stop", &self.0])
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[tokio::test]
#[ignore = "requires a reachable user systemd instance"]
async fn live_a_daemon_started_from_a_stopped_scope_keeps_running() -> Result<()> {
    let env = TestEnv::new()?;
    // keek's socket stays in the throwaway runtime folder, while systemd-run still
    // finds the developer's user manager through this link.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    std::os::unix::fs::symlink(
        std::path::Path::new(&runtime).join("systemd"),
        env.runtime_dir().join("systemd"),
    )?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let scope = AgentScope(format!(
        "keek-live-agent-{}-{nanos}.scope",
        std::process::id()
    ));

    let mut command = Command::new("systemd-run");
    command.args([
        "--user",
        "--scope",
        "--collect",
        "--quiet",
        &format!("--unit={}", scope.0),
        "--",
        env!("CARGO_BIN_EXE_keek"),
        "mcp",
    ]);
    env.isolate(&mut command);
    command.env("PATH", std::env::var_os("PATH").context("PATH is not set")?);
    let stopped_agent = ().serve(TokioChildProcess::new(command)?).await?;
    let pid = common::keek_status(&stopped_agent).await?.pid;
    let other_agent = env.connect_mcp().await?;
    assert_eq!(common::keek_status(&other_agent).await?.pid, pid);

    let cgroup = std::fs::read_to_string(format!("/proc/{pid}/cgroup"))?;
    println!("daemon {pid} cgroup: {}", cgroup.trim());
    if cgroup.contains(&scope.0) {
        bail!("the daemon runs inside the agent scope: {cgroup}");
    }

    let stop = Command::new("systemctl")
        .args(["--user", "stop", &scope.0])
        .status()
        .await?;
    assert!(stop.success(), "systemctl stop exited with {stop}");
    tokio::time::sleep(Duration::from_millis(IDLE_LIMIT_MS * 2)).await;

    assert!(
        common::keek_status(&stopped_agent).await.is_err(),
        "the stopped agent's keek mcp still answers"
    );
    assert!(
        !common::process_is_gone(pid),
        "the daemon died with the agent scope"
    );
    assert_eq!(common::keek_status(&other_agent).await?.pid, pid);
    let environ = std::fs::read_to_string(format!("/proc/{pid}/environ"))?;
    let vars: Vec<&str> = environ.split('\0').collect();
    for expected in [
        format!("XDG_RUNTIME_DIR={}", env.runtime_dir().display()),
        format!("WAYLAND_DISPLAY={FAKE_WAYLAND_DISPLAY}"),
        format!("HYPRLAND_INSTANCE_SIGNATURE={FAKE_HYPRLAND_SIGNATURE}"),
    ] {
        assert!(vars.contains(&expected.as_str()), "missing {expected}");
    }
    println!("daemon {pid}: still running after {} stopped", scope.0);

    other_agent.cancel().await?;
    common::wait_until("the daemon exits", || common::process_is_gone(pid)).await?;
    Ok(())
}
