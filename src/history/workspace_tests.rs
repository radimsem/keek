use std::path::Path;
use std::sync::Mutex;

use super::{ReturnTarget, WorkspaceError, enter, leave};
use crate::process::{ProcessError, ProcessFuture, ProcessRunner};

struct Host {
    active: Option<&'static str>,
    eval_reply: &'static str,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Host {
    fn active(reply: &'static str) -> Self {
        Self {
            active: Some(reply),
            eval_reply: "ok",
            calls: Mutex::default(),
        }
    }

    fn failing() -> Self {
        Self {
            active: None,
            ..Self::active("")
        }
    }

    fn evals(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|args| args[0] == "eval")
            .map(|args| args[1].clone())
            .collect()
    }
}

impl ProcessRunner for Host {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        cwd: Option<&'a Path>,
    ) -> ProcessFuture<'a> {
        Box::pin(async move {
            assert_eq!(program, "hyprctl");
            assert!(cwd.is_none());
            self.calls
                .lock()
                .unwrap()
                .push(args.iter().map(|arg| (*arg).into()).collect());
            match args {
                ["activeworkspace", "-j"] => {
                    self.active
                        .map(str::to_owned)
                        .ok_or_else(|| ProcessError::Failed {
                            program: program.into(),
                            message: "Hyprland is unavailable".into(),
                        })
                }
                ["eval", _] => Ok(self.eval_reply.into()),
                _ => panic!("unexpected hyprctl arguments: {args:?}"),
            }
        })
    }
}

#[tokio::test]
async fn entering_records_where_the_developer_was_and_switches_to_history() {
    let runner = Host::active(r#"{"id":3,"name":"3"}"#);
    assert_eq!(
        enter(&runner).await.unwrap(),
        Some(ReturnTarget("3".into()))
    );
    assert_eq!(
        runner.calls.into_inner().unwrap(),
        [
            ["activeworkspace", "-j"],
            [
                "eval",
                "hl.dispatch(hl.dsp.focus({ workspace = 'name:keek-history' }))",
            ],
        ]
    );
}

#[tokio::test]
async fn a_named_workspace_returns_by_its_quoted_name() {
    let runner = Host::active(r#"{"id":-98,"name":"d\\e's"}"#);
    leave(&runner, enter(&runner).await.unwrap().as_ref())
        .await
        .unwrap();
    assert!(runner.evals()[1].contains(r"workspace = 'name:d\\e\'s'"));
}

#[tokio::test]
async fn entering_from_the_history_workspace_keeps_no_return_target() {
    let runner = Host::active(r#"{"id":-99,"name":"keek-history"}"#);
    let target = enter(&runner).await.unwrap();
    assert_eq!(target, None);
    leave(&runner, target.as_ref()).await.unwrap();
    assert_eq!(runner.calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_failed_hyprctl_is_an_error_the_window_opens_past() {
    let runner = Host::failing();
    let error = enter(&runner).await.unwrap_err();
    assert!(matches!(error, WorkspaceError::Hyprctl(_)));
    assert!(!error.to_string().contains(".."), "{error}");
    assert!(runner.evals().is_empty());
}

#[tokio::test]
async fn a_special_workspace_is_not_a_return_target() {
    let runner = Host::active(r#"{"id":-97,"name":"special:scratchpad"}"#);
    assert_eq!(enter(&runner).await.unwrap(), None);
}

#[tokio::test]
async fn an_unreadable_active_workspace_still_allows_entering_history() {
    for reply in ["not JSON", "{}"] {
        let runner = Host::active(reply);
        assert_eq!(enter(&runner).await.unwrap(), None);
        assert_eq!(runner.evals().len(), 1);
    }
}

#[tokio::test]
async fn a_rejected_focus_is_an_error_even_when_hyprctl_exits_successfully() {
    let runner = Host {
        eval_reply: "focus failed",
        ..Host::active(r#"{"id":3,"name":"3"}"#)
    };
    assert!(matches!(
        enter(&runner).await,
        Err(WorkspaceError::Hyprctl(ProcessError::Failed { .. }))
    ));
}
