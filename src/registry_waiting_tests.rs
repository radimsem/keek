use super::super::waiting::{no_place_refusal, waiting_progress};
use super::*;
use crate::ipc::{SessionSnapshot, WaitId};
use crate::viewer::{SessionInfo, SlotId, Viewer, ViewerFuture, WaitingInfo};
use std::time::{Duration, Instant};

struct ManualClock(Mutex<Instant>);

impl ManualClock {
    fn advance(&self, duration: Duration) {
        *self.0.lock().unwrap() += duration;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }

    fn local_time(&self) -> chrono::DateTime<chrono::Local> {
        FixedClock.local_time()
    }
}

fn open_request(project: &str, worktree: PathBuf) -> Request {
    Request::OpenSession {
        project: project.into(),
        worktree,
        goal: "goal".into(),
        checks: vec!["check".into()],
    }
}

async fn submit_open(
    h: &mut Harness,
    worktree: PathBuf,
    events: Option<mpsc::Sender<Event>>,
    opener: Option<watch::Receiver<()>>,
) -> oneshot::Receiver<Response> {
    let (reply, answer) = oneshot::channel();
    h.registry
        .handle_connection(opener, open_request("app", worktree), reply, events)
        .await;
    if let Some(prepared) = h.registry.preparing.join_next().await {
        h.registry.prepared(prepared.unwrap()).await;
    }
    answer
}

fn assert_pending(answer: &mut oneshot::Receiver<Response>) {
    let result = answer.try_recv();
    assert!(
        matches!(result, Err(oneshot::error::TryRecvError::Empty)),
        "expected the open to wait, got {result:?}"
    );
}

async fn wait(
    h: &mut Harness,
    worktree: PathBuf,
    events: Option<mpsc::Sender<Event>>,
) -> oneshot::Receiver<Response> {
    let mut answer = submit_open(h, worktree, events, None).await;
    assert_pending(&mut answer);
    answer
}

async fn fill_places(h: &mut Harness) -> Vec<SessionName> {
    let mut sessions = Vec::new();
    for place in 1..=h.registry.dependencies.cap {
        sessions.push(h.open(h.worktree(&format!("worktree-{place}"))).await);
    }
    sessions
}

fn opened(response: Response) -> SessionName {
    let Response::Opened { session, .. } = response else {
        panic!("expected an opened session, got {response:?}");
    };
    session
}

#[tokio::test]
async fn a_fifth_open_waits_and_opens_when_a_running_session_finishes() {
    let mut h = Harness::new(4);
    let running = fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let (events, mut progress) = mpsc::channel(8);
    let answer = wait(&mut h, fifth, Some(events)).await;
    assert_eq!(h.registry.waiting.len(), 1);
    assert_eq!(
        progress.try_recv().unwrap(),
        Event::Progress {
            message: "Waiting for a place: 4 of 4 sessions running (0:00)".into(),
        }
    );

    h.finish(running[0].clone()).await;

    assert!(h.registry.waiting.is_empty());
    assert_eq!(h.registry.sessions.len(), 4);
    opened(answer.await.unwrap());
}

#[tokio::test]
async fn waiting_opens_are_admitted_first_come_first_served() {
    let mut h = Harness::new(4);
    let running = fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let sixth = h.worktree("sixth");
    let first = wait(&mut h, fifth.clone(), None).await;
    let mut second = wait(&mut h, sixth.clone(), None).await;

    h.finish(running[0].clone()).await;

    assert_pending(&mut second);
    assert_eq!(h.registry.waiting.len(), 1);
    assert!(h.registry.worktree_is_open(&fifth));
    let admitted = opened(first.await.unwrap());
    assert_eq!(h.registry.sessions[&admitted].worktree, fifth);

    h.finish(running[1].clone()).await;

    assert!(h.registry.waiting.is_empty());
    assert!(h.registry.worktree_is_open(&sixth));
    let admitted = opened(second.await.unwrap());
    assert_eq!(h.registry.sessions[&admitted].worktree, sixth);
}

#[tokio::test]
async fn an_open_for_a_worktree_already_waiting_is_refused() {
    let mut h = Harness::new(4);
    fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let mut first = wait(&mut h, fifth.clone(), None).await;

    let mut duplicate = submit_open(&mut h, fifth, None, None).await;

    let message = refused(duplicate.try_recv().unwrap());
    assert!(message.contains("already open"), "{message}");
    assert_pending(&mut first);
    assert_eq!(h.registry.waiting.len(), 1);
}

#[tokio::test]
async fn a_cancelled_waiting_open_leaves_the_queue() {
    let mut h = Harness::new(4);
    fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let answer = wait(&mut h, fifth, None).await;
    assert_eq!(h.registry.waiting.len(), 1);

    drop(answer);
    h.registry.tick_waiting().await;

    assert!(h.registry.waiting.is_empty());
}

#[derive(Default)]
struct WaitingViewer(Mutex<Vec<WaitingInfo>>);

impl Viewer for WaitingViewer {
    fn opened(&self, _: SessionInfo, _: watch::Receiver<SessionSnapshot>) -> ViewerFuture<'_> {
        Box::pin(async {})
    }

    fn closed(&self, _: SlotId) -> ViewerFuture<'_> {
        Box::pin(async {})
    }

    fn waiting(&self, waiting: Vec<WaitingInfo>) -> ViewerFuture<'_> {
        Box::pin(async move { *self.0.lock().unwrap() = waiting })
    }
}

#[tokio::test]
async fn cancelling_a_wait_from_the_bar_tells_the_agent_not_to_retry() {
    let mut h = Harness::new(4);
    let viewer = Arc::new(WaitingViewer::default());
    h.registry.dependencies.viewer = viewer.clone();
    fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let sixth = h.worktree("sixth");
    let mut first = wait(&mut h, fifth, None).await;
    let mut cancelled = wait(&mut h, sixth, None).await;
    let (first_id, id) = {
        let waiting = viewer.0.lock().unwrap();
        (waiting[0].id, waiting[1].id)
    };

    assert_eq!(
        h.request(Request::CancelWait { id }).await,
        Response::Accepted
    );
    assert_eq!(
        refused(cancelled.try_recv().unwrap()),
        "The developer cancelled this verification from the keek bar. Don't open it again; report that the change was not verified."
    );
    assert_pending(&mut first);
    assert_eq!(h.registry.waiting.len(), 1);
    let published_ids: Vec<_> = viewer
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|waiter| waiter.id)
        .collect();
    assert_eq!(published_ids, [first_id]);
}

#[tokio::test]
async fn cancelling_an_unknown_wait_is_refused() {
    let mut h = Harness::new(4);
    assert_eq!(
        refused(h.request(Request::CancelWait { id: WaitId(99) }).await),
        "No verification is waiting as 99. It may have opened already."
    );
}

#[tokio::test]
async fn a_disconnected_waiting_open_leaves_the_queue_and_takes_no_place() {
    let clock = Arc::new(ManualClock(Mutex::new(Instant::now())));
    let mut h = Harness::with_clock(4, clock.clone());
    let running = fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let (alive, opener) = watch::channel(());
    let mut answer = submit_open(&mut h, fifth, None, Some(opener)).await;
    assert_pending(&mut answer);
    assert_eq!(h.registry.waiting.len(), 1);

    drop(alive);
    clock.advance(Duration::from_secs(1));
    h.registry.tick_waiting().await;

    assert!(h.registry.waiting.is_empty());
    assert!(matches!(
        answer.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
    h.finish(running[0].clone()).await;
    assert_eq!(h.registry.sessions.len(), 3);
}

#[tokio::test]
async fn shutdown_is_refused_while_an_open_waits() {
    let mut h = Harness::new(1);
    fill_places(&mut h).await;
    let second = h.worktree("second");
    let _answer = wait(&mut h, second, None).await;

    assert!(matches!(
        h.registry.shutdown(),
        Response::ShutdownRefused { open_sessions: 2 }
    ));
    assert!(h.registry.keeps_daemon_alive());
}

#[tokio::test]
async fn a_waiting_open_reports_progress_every_ten_seconds() {
    let clock = Arc::new(ManualClock(Mutex::new(Instant::now())));
    let mut h = Harness::with_clock(4, clock.clone());
    fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let (events, mut progress) = mpsc::channel(8);
    let _answer = wait(&mut h, fifth, Some(events)).await;
    assert_eq!(
        progress.try_recv(),
        Ok(Event::Progress {
            message: "Waiting for a place: 4 of 4 sessions running (0:00)".into(),
        })
    );

    clock.advance(Duration::from_secs(10));
    h.registry.tick_waiting().await;
    assert_eq!(
        progress.try_recv(),
        Ok(Event::Progress {
            message: "Waiting for a place: 4 of 4 sessions running (0:10)".into(),
        })
    );

    clock.advance(Duration::from_secs(9));
    h.registry.tick_waiting().await;
    assert_eq!(progress.try_recv(), Err(mpsc::error::TryRecvError::Empty));

    clock.advance(Duration::from_secs(31));
    h.registry.tick_waiting().await;
    assert_eq!(
        progress.try_recv(),
        Ok(Event::Progress {
            message: "Waiting for a place: 4 of 4 sessions running (0:50)".into(),
        })
    );
    assert_eq!(progress.try_recv(), Err(mpsc::error::TryRecvError::Empty));
}

#[tokio::test]
async fn a_waiting_open_is_refused_after_thirty_minutes() {
    let clock = Arc::new(ManualClock(Mutex::new(Instant::now())));
    let mut h = Harness::with_clock(4, clock.clone());
    fill_places(&mut h).await;
    let fifth = h.worktree("fifth");
    let mut answer = wait(&mut h, fifth, None).await;

    clock.advance(Duration::from_secs(29 * 60 + 59));
    h.registry.tick_waiting().await;
    assert_pending(&mut answer);

    clock.advance(Duration::from_secs(1));
    h.registry.tick_waiting().await;
    assert_eq!(
        answer.try_recv(),
        Ok(Response::Refused {
            message: "No place freed up in 30 minutes: 4 sessions are still running. Close one from the keek bar, or try again later.".into(),
        })
    );
    assert!(h.registry.waiting.is_empty());
}

#[test]
fn copy_counts_one_session_in_the_singular() {
    assert_eq!(
        no_place_refusal(1),
        "No place freed up in 30 minutes: 1 session is still running. Close one from the keek bar, or try again later."
    );
    assert_eq!(
        waiting_progress(1, 1, Duration::from_secs(75)),
        "Waiting for a place: 1 of 1 session running (1:15)"
    );
}

#[tokio::test]
async fn waiting_worktrees_of_one_project_bind_as_writer_then_copy_when_admitted() {
    let mut h = Harness::new(2);
    let config = h.directory.path().join("config");
    let mut running = Vec::new();
    for project in ["other-one", "other-two"] {
        std::fs::copy(
            config.join("app.toml"),
            config.join(format!("{project}.toml")),
        )
        .unwrap();
        let worktree = h.worktree(project);
        running.push(opened(h.request(open_request(project, worktree)).await));
    }
    std::fs::write(
        config.join("app.toml"),
        "start = \"true\"\npersist = [\".config/chromium\"]\n",
    )
    .unwrap();
    let first = h.worktree("a");
    let second = h.worktree("another-worktree/a");
    let writer = wait(&mut h, first, None).await;
    let mut copy = wait(&mut h, second, None).await;
    assert!(!h.directory.path().join("sign-ins/app").exists());

    let mut running = running.into_iter();
    h.finish(running.next().unwrap()).await;
    assert_eq!(h.registry.sessions.len(), 2);
    assert_pending(&mut copy);
    let writer = opened(writer.await.unwrap());
    h.finish(running.next().unwrap()).await;
    assert_eq!(h.registry.sessions.len(), 2);
    let copy = opened(copy.await.unwrap());

    assert_eq!(
        *h.controls.roles.lock().unwrap(),
        [
            None,
            None,
            Some(SignInsRole::Writer),
            Some(SignInsRole::Copy)
        ]
    );
    h.finish(copy).await;
    h.finish(writer).await;
}
