//! The History Workspace is the named Hyprland workspace `keek-history`.
//! A caller keeps the last return target when activating History again from that workspace.
//! If switching fails on first activation, the caller can open History on the current workspace.

use serde_json::Value;

use crate::compositor::check_eval;
use crate::process::{ProcessError, ProcessRunner};

pub const HISTORY_WORKSPACE: &str = "keek-history";

/// A workspace selector escaped for a single-quoted Lua string.
#[derive(Debug, PartialEq, Eq)]
pub struct ReturnTarget(String);

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("Couldn't switch workspaces: {0}. The History window opens on this workspace.")]
    Hyprctl(#[from] ProcessError),
}

pub fn return_target(active: &Value) -> Option<ReturnTarget> {
    let name = active
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if name == HISTORY_WORKSPACE || name.starts_with("special:") {
        return None;
    }
    if let Some(id) = active
        .get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
    {
        return Some(ReturnTarget(id.to_string()));
    }
    if name.is_empty() {
        return None;
    }
    let name = name.replace('\\', "\\\\").replace('\'', "\\'");
    Some(ReturnTarget(format!("name:{name}")))
}

pub async fn enter(runner: &dyn ProcessRunner) -> Result<Option<ReturnTarget>, WorkspaceError> {
    let active = runner
        .output("hyprctl", &["activeworkspace", "-j"], None)
        .await?;
    let target = serde_json::from_str(&active)
        .ok()
        .as_ref()
        .and_then(return_target);
    focus(runner, &format!("name:{HISTORY_WORKSPACE}")).await?;
    Ok(target)
}

pub async fn leave(
    runner: &dyn ProcessRunner,
    target: Option<&ReturnTarget>,
) -> Result<(), WorkspaceError> {
    if let Some(target) = target {
        focus(runner, &target.0).await?;
    }
    Ok(())
}

async fn focus(runner: &dyn ProcessRunner, selector: &str) -> Result<(), WorkspaceError> {
    let script = format!("hl.dispatch(hl.dsp.focus({{ workspace = '{selector}' }}))");
    check_eval(runner.output("hyprctl", &["eval", &script], None).await?)?;
    Ok(())
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
