use super::*;
use std::io::Write;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl LogBuffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = Self;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn capture_logs() -> (LogBuffer, tracing::subscriber::DefaultGuard) {
    let buffer = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_max_level(tracing::Level::WARN)
        .with_writer(buffer.clone())
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    (buffer, guard)
}

fn refusal_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.contains("open_session refused"))
        .collect()
}

struct SecretFailingFactory;
impl DriverFactory for SecretFailingFactory {
    fn open<'a>(
        &'a self,
        _: &'a SessionFolder,
        _: &'a crate::session::Opening,
        _: &'a crate::session::Mounts,
    ) -> crate::session::OpenDriverFuture<'a> {
        Box::pin(async {
            Err(SessionError::Refused(
                "plugin failed with super-secret-value".into(),
            ))
        })
    }
}

struct FailingInstallCompositor;
impl crate::compositor::Compositor for FailingInstallCompositor {
    fn window_events(&self) -> crate::compositor::EventsFuture<'_> {
        Box::pin(async { Ok(None) })
    }
    fn place_window(
        &self,
        _: Option<crate::compositor::WindowPid>,
        _: crate::compositor::Placement,
        _: Option<crate::compositor::WindowEvents>,
    ) -> crate::compositor::WindowFuture<'_> {
        unreachable!()
    }
    fn workspace(&self, places: usize) -> crate::compositor::WorkspaceFuture<'_> {
        Box::pin(async move { Ok(reference_workspace(places)) })
    }
    fn install(&self) -> CompositorFuture<'_> {
        Box::pin(async {
            Err(ProcessError::Failed {
                program: "fake compositor".into(),
                message: "fixture install failed".into(),
            })
        })
    }
    fn remove(&self) -> CompositorFuture<'_> {
        Box::pin(async { Ok(()) })
    }
}

struct ManualClock(Mutex<Instant>);
impl Clock for ManualClock {
    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }
    fn local_time(&self) -> chrono::DateTime<chrono::Local> {
        FixedClock.local_time()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_open_is_logged_once_at_warn_with_the_session_name_and_masked_reason() {
    let (logs, _guard) = capture_logs();
    let mut h = Harness::new(1);
    std::fs::write(
        h.directory.path().join("config/app.env"),
        "TOKEN=super-secret-value\n",
    )
    .unwrap();
    h.registry.dependencies.factory = Arc::new(SecretFailingFactory);
    let worktree = h.worktree("secret-fail");
    let message = refused(
        h.request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await,
    );
    assert!(message.contains("[masked]"), "{message}");
    let text = logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    let line = lines[0];
    assert!(line.contains("WARN"), "{line}");
    assert!(line.contains("app_12-30-04"), "{line}");
    assert!(line.contains("[masked]"), "{line}");
    assert!(!text.contains("super-secret-value"), "logs:\n{text}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_shutdown_open_refusal_is_logged_once_at_warn_with_the_project() {
    let (logs, _guard) = capture_logs();
    let mut h = Harness::new(1);
    assert_eq!(h.registry.shutdown(), Response::ShuttingDown);
    let worktree = h.worktree("shutting-down");
    let message = refused(
        h.request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await,
    );
    assert!(message.contains("ShuttingDown"), "{message}");
    let text = logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("project=app"), "{}", lines[0]);
    assert!(lines[0].contains("ShuttingDown"), "{}", lines[0]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_prepared_open_refusal_is_logged_once_at_warn_with_the_project() {
    let (logs, _guard) = capture_logs();
    let mut h = Harness::new(1);
    h.registry.dependencies.host.wayland = None;
    let worktree = h.worktree("no-wayland");
    let message = refused(
        h.request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await,
    );
    assert!(message.contains("WAYLAND_DISPLAY"), "{message}");
    let text = logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("project=app"), "{}", lines[0]);
    assert!(lines[0].contains("WAYLAND_DISPLAY"), "{}", lines[0]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_duplicate_worktree_refusal_is_logged_once_at_warn_with_the_project() {
    let mut h = Harness::new(2);
    let worktree = h.worktree("dup");
    let session = h.open(worktree.clone()).await;
    let (logs, _guard) = capture_logs();
    let message = refused(
        h.request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await,
    );
    assert!(message.contains("already open"), "{message}");
    let text = logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("project=app"), "{}", lines[0]);
    assert!(lines[0].contains("already open"), "{}", lines[0]);
    h.finish(session).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_claim_failure_after_naming_is_logged_once_at_warn_with_the_session_name() {
    let (logs, _guard) = capture_logs();
    let mut h = Harness::new(1);
    h.registry.dependencies.compositor = Arc::new(FailingInstallCompositor);
    let worktree = h.worktree("claim-fail");
    let message = refused(
        h.request(Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        })
        .await,
    );
    assert!(message.contains("fixture install failed"), "{message}");
    let text = logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("app_12-30-04"), "{}", lines[0]);
    assert!(lines[0].contains("fixture install failed"), "{}", lines[0]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_cancelled_or_timed_out_wait_is_logged_once_at_warn_with_the_project() {
    let clock = Arc::new(ManualClock(Mutex::new(Instant::now())));
    let mut h = Harness::with_clock(1, clock.clone());
    let first = h.open(h.worktree("one")).await;

    let (cancel_logs, cancel_guard) = capture_logs();
    let (reply, cancel_answer) = oneshot::channel();
    h.registry
        .handle(
            Request::OpenSession {
                project: "app".into(),
                worktree: h.worktree("two"),
                goal: "goal".into(),
                checks: vec!["check".into()],
            },
            reply,
            None,
        )
        .await;
    let prepared = h.registry.preparing.join_next().await.unwrap().unwrap();
    h.registry.prepared(prepared).await;
    assert_eq!(
        h.request(Request::CancelWait {
            id: crate::ipc::WaitId(1),
        })
        .await,
        Response::Accepted
    );
    let message = refused(cancel_answer.await.unwrap());
    assert!(message.contains("cancelled"), "{message}");
    let text = cancel_logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("project=app"), "{}", lines[0]);
    drop(cancel_guard);

    let (timeout_logs, _timeout_guard) = capture_logs();
    let (reply, timeout_answer) = oneshot::channel();
    h.registry
        .handle(
            Request::OpenSession {
                project: "app".into(),
                worktree: h.worktree("three"),
                goal: "goal".into(),
                checks: vec!["check".into()],
            },
            reply,
            None,
        )
        .await;
    let prepared = h.registry.preparing.join_next().await.unwrap().unwrap();
    h.registry.prepared(prepared).await;
    {
        let mut now = clock.0.lock().unwrap();
        *now += Duration::from_secs(30 * 60);
    }
    h.registry.tick_waiting().await;
    let message = refused(timeout_answer.await.unwrap());
    assert!(message.contains("No place freed up"), "{message}");
    let text = timeout_logs.text();
    let lines = refusal_lines(&text);
    assert_eq!(lines.len(), 1, "logs:\n{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("project=app"), "{}", lines[0]);
    h.finish(first).await;
}
