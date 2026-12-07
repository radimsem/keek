use super::{
    rail::{TakeoverHost, rail_harness},
    *,
};
use crate::ipc::ControlState;
use crate::viewer::ViewerCommand;
use std::time::Duration;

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
