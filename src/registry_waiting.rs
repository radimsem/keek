use super::*;
use crate::ipc::WaitId;
use crate::viewer::WaitingInfo;
use chrono::{DateTime, Utc};
use std::time::{Duration, Instant};

pub(super) const WAIT_LIMIT: Duration = Duration::from_secs(30 * 60);
pub(super) const PROGRESS_EVERY: Duration = Duration::from_secs(10);
pub(super) const DEVELOPER_CANCELLED: &str = "The developer cancelled this verification from the keek bar. Don't open it again; report that the change was not verified.";

pub(super) struct Waiter {
    id: WaitId,
    opening: Opening,
    reply: oneshot::Sender<Response>,
    opener: Option<watch::Receiver<()>>,
    since: Instant,
    since_utc: DateTime<Utc>,
    progressed: Instant,
}

impl Waiter {
    fn abandoned(&self) -> bool {
        self.reply.is_closed() || opener_gone(self.opener.as_ref())
    }
}

fn opener_gone(opener: Option<&watch::Receiver<()>>) -> bool {
    opener.is_some_and(|opener| opener.has_changed().is_err())
}

impl Registry {
    pub async fn prepared(&mut self, prepared: Prepared) {
        let Prepared {
            project,
            result,
            reply,
            opener,
        } = prepared;
        let opening = match result {
            Ok(opening) => opening,
            Err(error) => {
                let message = error.to_string();
                opening::log_open_refusal(None, &project, &message);
                let _ = reply.send(Response::Refused { message });
                return;
            }
        };
        if reply.is_closed() || opener_gone(opener.as_ref()) {
            return;
        }
        if self.worktree_is_open(&opening.worktree)
            || self
                .waiting
                .iter()
                .any(|waiter| waiter.opening.worktree == opening.worktree)
        {
            let message = opening::already_open(&opening.worktree).to_string();
            opening::log_open_refusal(None, &opening.project, &message);
            let _ = reply.send(Response::Refused { message });
        } else if self.waiting.is_empty() && self.sessions.len() < self.dependencies.cap {
            self.open_now(opening, opener, reply).await;
        } else {
            self.wait_for_place(opening, opener, reply).await;
        }
    }

    async fn wait_for_place(
        &mut self,
        opening: Opening,
        opener: Option<watch::Receiver<()>>,
        reply: oneshot::Sender<Response>,
    ) {
        let since = self.dependencies.clock.now();
        let since_utc = self.dependencies.clock.local_time().with_timezone(&Utc);
        opening.progress.send(&waiting_progress(
            self.sessions.len(),
            self.dependencies.cap,
            Duration::ZERO,
        ));
        self.waiting.push_back(Waiter {
            id: WaitId(self.next_wait),
            opening,
            reply,
            opener,
            since,
            since_utc,
            progressed: since,
        });
        self.next_wait += 1;
        self.publish_waiting().await;
    }

    pub(super) async fn admit_waiting(&mut self) {
        let before = self.waiting.len();
        while self.sessions.len() < self.dependencies.cap {
            let Some(waiter) = self.waiting.pop_front() else {
                break;
            };
            if !waiter.abandoned() {
                self.open_now(waiter.opening, waiter.opener, waiter.reply)
                    .await;
            }
        }
        if self.waiting.len() != before {
            self.publish_waiting().await;
        }
    }

    pub(super) async fn cancel_wait(&mut self, id: WaitId) -> Response {
        let Some(waiter) = self
            .waiting
            .iter()
            .position(|waiter| waiter.id == id)
            .and_then(|index| self.waiting.remove(index))
        else {
            return Response::Refused {
                message: format!("No verification is waiting as {id}. It may have opened already."),
            };
        };

        opening::log_open_refusal(None, &waiter.opening.project, DEVELOPER_CANCELLED);
        let _ = waiter.reply.send(Response::Refused {
            message: DEVELOPER_CANCELLED.into(),
        });
        self.publish_waiting().await;
        Response::Accepted
    }

    pub async fn tick_waiting(&mut self) {
        let before = self.waiting.len();
        let now = self.dependencies.clock.now();
        let running = self.sessions.len();
        let cap = self.dependencies.cap;
        for _ in 0..before {
            let Some(mut waiter) = self.waiting.pop_front() else {
                break;
            };
            if waiter.abandoned() {
                continue;
            }
            let waited = now.duration_since(waiter.since);
            if waited >= WAIT_LIMIT {
                let message = no_place_refusal(running);
                opening::log_open_refusal(None, &waiter.opening.project, &message);
                let _ = waiter.reply.send(Response::Refused { message });
                continue;
            }
            if now.duration_since(waiter.progressed) >= PROGRESS_EVERY {
                waiter
                    .opening
                    .progress
                    .send(&waiting_progress(running, cap, waited));
                waiter.progressed = now;
            }
            self.waiting.push_back(waiter);
        }
        if self.waiting.len() != before {
            self.publish_waiting().await;
        }
    }

    async fn publish_waiting(&self) {
        self.dependencies
            .viewer
            .waiting(
                self.waiting
                    .iter()
                    .map(|waiter| WaitingInfo {
                        id: waiter.id,
                        project: waiter.opening.project.clone(),
                        branch: waiter.opening.revision.branch.clone(),
                        since: waiter.since_utc,
                    })
                    .collect(),
            )
            .await;
    }
}

pub(super) fn waiting_progress(running: usize, cap: usize, waited: Duration) -> String {
    let seconds = waited.as_secs();
    let sessions = if cap == 1 { "session" } else { "sessions" };
    format!(
        "Waiting for a place: {running} of {cap} {sessions} running ({}:{:02})",
        seconds / 60,
        seconds % 60,
    )
}

pub(super) fn no_place_refusal(running: usize) -> String {
    let sessions = if running == 1 {
        "session is"
    } else {
        "sessions are"
    };
    format!(
        "No place freed up in 30 minutes: {running} {sessions} still running. Close one from the keek bar, or try again later."
    )
}
