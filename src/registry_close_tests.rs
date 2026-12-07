use super::{
    rail::{TakeoverHost, rail_harness},
    *,
};
use crate::ipc::ControlState;
use crate::session::{Mounts, OpenDriverFuture, Opening};
use crate::sign_ins::SignInsRole;
use crate::viewer::{SlotId, ViewerCommand, ViewerMessage};
use std::time::Duration;
use std::{future::Future, pin::Pin};
use tokio::sync::Notify;

fn videos(h: &Harness) -> PathBuf {
    h.directory.path().join("videos/keek/app/2026-01-15")
}

fn report(h: &Harness) -> String {
    let path = std::fs::read_dir(videos(h))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with("_incomplete_report.md"))
        .expect("an Incomplete report was filed");
    std::fs::read_to_string(path).unwrap()
}

fn stop_message(h: &Harness) -> String {
    format!(
        "The developer stopped this Agent Session. Its Evidence is filed as Incomplete at {}.",
        videos(h).display()
    )
}

fn call(name: &SessionName, tool: &str) -> Request {
    Request::CallTool {
        session: name.clone(),
        tool: tool.into(),
        arguments: json!({}),
    }
}

fn close(name: &SessionName) -> Request {
    Request::CloseSession {
        session: name.clone(),
        summary: "verified".into(),
    }
}

async fn send(h: &mut Harness, request: Request) -> oneshot::Receiver<Response> {
    let (reply, answer) = oneshot::channel();
    h.registry.handle(request, reply, None).await;
    answer
}

async fn stop(h: &mut Harness, n: usize, id: &SessionName) -> Response {
    h.request(Request::StopSession { n, id: id.clone() }).await
}

async fn finish(h: &mut Harness) {
    let finished = tokio::time::timeout(Duration::from_secs(5), h.registry.tasks.join_next())
        .await
        .expect("the stopped session did not finish")
        .unwrap()
        .unwrap();
    h.registry.finished(finished).await;
}

async fn wait_for_driver(h: &Harness) {
    tokio::time::timeout(Duration::from_secs(5), h.controls.started.notified())
        .await
        .expect("the driver call did not start");
}

async fn wait_for_control(
    events: &mut watch::Receiver<SessionSnapshot>,
    ready: impl Fn(&ControlState) -> bool,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready(&events.borrow_and_update().control) {
            events.changed().await.unwrap();
        }
    })
    .await
    .expect("the session did not reach the expected control state");
}

#[derive(Default)]
struct InstallGate {
    entered: Notify,
    release: Notify,
}

struct InstallingFactory {
    gate: Arc<InstallGate>,
    factory: Arc<dyn DriverFactory>,
}

impl DriverFactory for InstallingFactory {
    fn prepare<'a>(
        &'a self,
        folder: &'a SessionFolder,
        opening: &'a Opening,
    ) -> Pin<Box<dyn Future<Output = Result<Mounts, SessionError>> + Send + 'a>> {
        Box::pin(async move {
            self.gate.entered.notify_one();
            self.gate.release.notified().await;
            self.factory.prepare(folder, opening).await
        })
    }

    fn open<'a>(
        &'a self,
        folder: &'a SessionFolder,
        opening: &'a Opening,
        mounts: &'a Mounts,
    ) -> OpenDriverFuture<'a> {
        self.factory.open(folder, opening, mounts)
    }
}

async fn start_install(
    h: &mut Harness,
) -> (SessionName, oneshot::Receiver<Response>, Arc<InstallGate>) {
    let gate = Arc::new(InstallGate::default());
    h.registry.dependencies.factory = Arc::new(InstallingFactory {
        gate: gate.clone(),
        factory: h.registry.dependencies.factory.clone(),
    });
    let worktree = h.worktree("a");
    let answer = send(
        h,
        Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        },
    )
    .await;
    let prepared = h.registry.preparing.join_next().await.unwrap().unwrap();
    h.registry.prepared(prepared).await;
    tokio::time::timeout(Duration::from_secs(5), gate.entered.notified())
        .await
        .expect("the install did not start");
    let name = h.registry.sessions.keys().next().unwrap().clone();
    (name, answer, gate)
}

#[tokio::test]
async fn stopping_a_session_while_its_install_runs_files_nothing() {
    let (mut h, _) = rail_harness();
    let (name, answer, _gate) = start_install(&mut h).await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(
        refused(answer.await.unwrap()),
        "The developer stopped this Agent Session before it opened. Nothing was recorded."
    );
    assert!(!h.directory.path().join("videos/keek/app").exists());
    assert!(
        !h.registry
            .dependencies
            .sessions_dir
            .join(name.to_string())
            .exists()
    );
    assert!(
        std::fs::read_dir(&h.registry.dependencies.journals_dir)
            .unwrap()
            .next()
            .is_none()
    );
    assert!(h.registry.is_empty());
    assert!(h.registry.cards.is_empty());
}

#[tokio::test]
async fn stopping_a_session_while_opening_releases_its_saved_sign_ins_writer_claim() {
    let mut h = Harness::new(2);
    std::fs::write(
        h.directory.path().join("config/app.toml"),
        "start = \"true\"\npersist = [\".config/chromium\"]\n",
    )
    .unwrap();
    let factory = h.registry.dependencies.factory.clone();
    let (name, answer, gate) = start_install(&mut h).await;
    assert_eq!(
        h.registry.sessions[&name].sign_ins.as_ref().unwrap().role,
        SignInsRole::Writer,
    );
    let lock = h
        .directory
        .path()
        .join("sign-ins/app/home/.config/chromium/SingletonLock");
    std::os::unix::fs::symlink("keek-12", &lock).unwrap();

    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    gate.release.notify_one();
    finish(&mut h).await;
    assert!(lock.symlink_metadata().is_err());

    h.registry.dependencies.factory = factory;
    let next = h.open(h.worktree("another-worktree/a")).await;
    assert_eq!(
        *h.controls.roles.lock().unwrap(),
        [Some(SignInsRole::Writer)]
    );
    assert_eq!(
        refused(answer.await.unwrap()),
        "The developer stopped this Agent Session before it opened. Nothing was recorded."
    );
    h.finish(next).await;
}

#[tokio::test]
async fn stopping_a_running_session_files_it_as_incomplete_with_the_bar_reason() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert!(report(&h).contains("The developer stopped this session from the bar."));
}

#[tokio::test]
async fn a_call_in_flight_gets_the_stop_message_with_the_evidence_folder() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    let answer = send(&mut h, call(&name, "slow")).await;
    wait_for_driver(&h).await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(refused(answer.await.unwrap()), stop_message(&h));
}

#[tokio::test]
async fn a_call_or_close_while_the_stop_renders_gets_the_same_message() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    h.controls.stop_hangs.store(true, Ordering::SeqCst);
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    wait_for_driver(&h).await;
    let mut call_answer = send(&mut h, call(&name, "click")).await;
    let mut close_answer = send(&mut h, close(&name)).await;
    assert_eq!(
        call_answer.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    );
    assert_eq!(
        close_answer.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    );
    h.controls.release.notify_one();
    finish(&mut h).await;
    assert_eq!(refused(call_answer.await.unwrap()), stop_message(&h));
    assert_eq!(refused(close_answer.await.unwrap()), stop_message(&h));
}

#[tokio::test]
async fn checks_and_help_during_stop_rendering_get_the_evidence_folder() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    h.controls.stop_hangs.store(true, Ordering::SeqCst);
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    wait_for_driver(&h).await;

    let mut answers = Vec::new();
    for request in [
        Request::MarkCheck {
            session: name.clone(),
            check: crate::timeline::CheckId(1),
            outcome: crate::timeline::CheckOutcome::Passed,
            comment: String::new(),
        },
        Request::AddCheck {
            session: name.clone(),
            text: "another check".into(),
        },
        Request::RequestHelp {
            session: name,
            reason: "Sign in".into(),
        },
    ] {
        answers.push(send(&mut h, request).await);
    }

    h.controls.release.notify_one();
    finish(&mut h).await;
    for answer in answers {
        assert_eq!(refused(answer.await.unwrap()), stop_message(&h));
    }
}

#[tokio::test]
async fn a_help_request_waiting_when_stopped_gets_the_stop_message() {
    let (mut h, _) = rail_harness();
    let name = h.open(h.worktree("one")).await;
    let mut events = h.registry.sessions[&name].events.clone();
    let answer = send(
        &mut h,
        Request::RequestHelp {
            session: name.clone(),
            reason: "Sign in".into(),
        },
    )
    .await;
    wait_for_control(&mut events, |control| {
        matches!(control, ControlState::HelpRequest { .. })
    })
    .await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(refused(answer.await.unwrap()), stop_message(&h));
}

#[tokio::test]
async fn stopping_during_a_takeover_ends_it_and_answers_the_held_call() {
    let (mut h, _) = rail_harness();
    h.registry.dependencies.runner =
        Arc::new(TakeoverHost(Runner(h.directory.path().join("videos"))));
    let name = h.open(h.worktree("one")).await;
    let mut events = h.registry.sessions[&name].events.clone();
    h.registry
        .control(ViewerCommand::TakeControl(name.clone()))
        .await;
    wait_for_control(&mut events, |control| {
        matches!(control, ControlState::Takeover { .. })
    })
    .await;
    let mut answer = send(&mut h, call(&name, "click")).await;
    tokio::task::yield_now().await;
    assert_eq!(answer.try_recv(), Err(oneshot::error::TryRecvError::Empty));
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(refused(answer.await.unwrap()), stop_message(&h));
    assert_eq!(
        report(&h)
            .matches("the developer stepped in and was in control")
            .count(),
        1
    );
}

#[tokio::test]
async fn the_next_call_after_a_stop_gets_the_stop_message_while_the_card_stays() {
    let (mut h, _) = rail_harness();
    let name = h.open(h.worktree("one")).await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(
        refused(stop(&mut h, 1, &name).await),
        "app has already ended. Nothing was stopped."
    );
    assert_eq!(
        refused(h.request(call(&name, "click")).await),
        stop_message(&h)
    );
}

#[tokio::test]
async fn the_next_call_after_a_stop_gets_the_stop_message_after_a_waiter_replaces_the_card() {
    let (mut h, _) = rail_harness();
    let stopped = h.open(h.worktree("one")).await;
    for worktree in ["two", "three", "four"] {
        h.open(h.worktree(worktree)).await;
    }
    let worktree = h.worktree("five");
    let mut waiter = send(
        &mut h,
        Request::OpenSession {
            project: "app".into(),
            worktree,
            goal: "goal".into(),
            checks: vec!["check".into()],
        },
    )
    .await;
    let prepared = h.registry.preparing.join_next().await.unwrap().unwrap();
    h.registry.prepared(prepared).await;
    assert_eq!(h.registry.waiting.len(), 1);
    assert_eq!(waiter.try_recv(), Err(oneshot::error::TryRecvError::Empty));

    assert_eq!(stop(&mut h, 1, &stopped).await, Response::Accepted);
    finish(&mut h).await;

    assert!(matches!(waiter.await.unwrap(), Response::Opened { .. }));
    assert!(!h.registry.cards.contains_key(&stopped));
    assert_eq!(
        refused(h.request(call(&stopped, "click")).await),
        stop_message(&h)
    );
}

#[tokio::test]
async fn replacing_a_seventeenth_card_forgets_the_oldest_stop_message() {
    let mut h = Harness::new(1);
    h.registry.dependencies.viewer = Arc::new(rail::RailViewer::default());
    let worktree = h.worktree("one");
    let mut name = h.open(worktree.clone()).await;
    let mut stopped = Vec::new();
    for _ in 0..17 {
        assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
        finish(&mut h).await;
        stopped.push(name);
        name = h.open(worktree.clone()).await;
    }

    let oldest = &stopped[0];
    assert!(
        refused(h.request(call(oldest, "click")).await)
            .starts_with(&format!("Unknown Agent Session {oldest}."))
    );
    for recent in &stopped[1..] {
        assert_eq!(
            refused(h.request(call(recent, "click")).await),
            stop_message(&h)
        );
    }
}

#[tokio::test]
async fn a_stop_whose_evidence_could_not_be_filed_says_so() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    std::fs::write(h.directory.path().join("videos"), "not a directory").unwrap();
    let answer = send(&mut h, call(&name, "slow")).await;
    wait_for_driver(&h).await;
    assert_eq!(stop(&mut h, 1, &name).await, Response::Accepted);
    finish(&mut h).await;
    assert_eq!(
        refused(answer.await.unwrap()),
        "The developer stopped this Agent Session. Its Evidence was not filed."
    );
}

#[tokio::test]
async fn a_stop_for_a_reused_slot_is_refused_and_stops_nothing() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    let stale = "app_00-00-00".parse().unwrap();
    assert_eq!(
        refused(stop(&mut h, 1, &stale).await),
        "Session 1 is now app, not the one you meant. Nothing was stopped."
    );
    assert!(matches!(
        h.request(call(&name, "click")).await,
        Response::ToolResult(_)
    ));
}

#[tokio::test]
async fn a_stop_for_a_closing_session_is_refused_and_keeps_its_verdict() {
    let mut h = Harness::new(2);
    let name = h.open(h.worktree("one")).await;
    h.mark(&name).await;
    h.controls.stop_hangs.store(true, Ordering::SeqCst);
    let answer = send(&mut h, close(&name)).await;
    wait_for_driver(&h).await;
    assert_eq!(
        refused(stop(&mut h, 1, &name).await),
        "app is already closing. Nothing was stopped."
    );
    h.controls.release.notify_one();
    finish(&mut h).await;
    assert!(matches!(answer.await.unwrap(), Response::Closed(value) if value["verdict"] == "Pass"));
}

#[tokio::test]
async fn a_stop_for_an_empty_slot_is_refused() {
    let mut h = Harness::new(4);
    let name = h.open(h.worktree("one")).await;
    assert_eq!(
        refused(stop(&mut h, 3, &name).await),
        "Session 3 isn't open. Nothing was stopped."
    );
}

#[tokio::test]
async fn dismissing_an_ended_card_closes_it() {
    let mut h = Harness::new(4);
    let (viewer, mut messages) = crate::viewer::channel();
    h.registry.dependencies.viewer = viewer;
    let name = h.open(h.worktree("one")).await;
    h.finish(name.clone()).await;
    assert!(h.registry.cards.contains_key(&name));
    while messages.try_recv().is_ok() {}

    assert_eq!(
        h.request(Request::DismissSession { n: 1, id: name }).await,
        Response::Accepted
    );
    assert!(h.registry.cards.is_empty());
    assert!(matches!(
        messages.try_recv().unwrap(),
        ViewerMessage::Closed(SlotId(0))
    ));
}

#[tokio::test]
async fn dismissing_a_running_session_is_refused() {
    let mut h = Harness::new(4);
    let name = h.open(h.worktree("one")).await;
    assert_eq!(
        refused(
            h.request(Request::DismissSession {
                n: 1,
                id: name.clone(),
            })
            .await
        ),
        "app is still running. Stop it to close its card."
    );
    assert!(matches!(
        h.request(call(&name, "click")).await,
        Response::ToolResult(_)
    ));
    h.finish(name).await;
}
