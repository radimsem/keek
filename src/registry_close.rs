use super::*;
use crate::viewer::SlotId;

enum Occupant<'a> {
    Running(&'a SessionName, &'a Entry),
    Ended(&'a SessionName, &'a EndedCard),
}

impl Occupant<'_> {
    fn identity(&self) -> (&SessionName, &str) {
        match self {
            Self::Running(name, entry) => (name, &entry.project),
            Self::Ended(name, card) => (name, &card.project),
        }
    }
}

impl Registry {
    fn occupant(&self, n: usize) -> Option<Occupant<'_>> {
        let slot = SlotId(n.checked_sub(1)?);
        self.sessions
            .iter()
            .find(|(_, entry)| entry.slot == slot)
            .map(|(name, entry)| Occupant::Running(name, entry))
            .or_else(|| {
                self.cards
                    .iter()
                    .find(|(_, card)| card.slot == slot)
                    .map(|(name, card)| Occupant::Ended(name, card))
            })
    }

    pub(super) fn stop_session(&mut self, n: usize, id: &SessionName) -> Response {
        let refuse = |message| Response::Refused { message };
        let Some(occupant) = self.occupant(n) else {
            return refuse(format!("Session {n} isn't open. Nothing was stopped."));
        };
        let (current, project) = occupant.identity();
        if current != id {
            return refuse(format!(
                "Session {n} is now {project}, not the one you meant. Nothing was stopped."
            ));
        }
        let ended = match occupant {
            Occupant::Running(_, entry) => {
                matches!(entry.events.borrow().state, SessionState::Ended(_))
            }
            Occupant::Ended(_, _) => true,
        };
        if ended {
            return refuse(format!("{project} has already ended. Nothing was stopped."));
        }
        let Some(entry) = self.sessions.get_mut(id) else {
            return self.unknown(id);
        };
        if entry.closing.swap(true, Ordering::SeqCst) {
            return refuse(format!(
                "{} is already closing. Nothing was stopped.",
                entry.project
            ));
        }
        entry.held = Some(Vec::new());
        entry.stop.send_replace(());
        Response::Accepted
    }

    pub(super) async fn dismiss_session(&mut self, n: usize, id: &SessionName) -> Response {
        let Some(occupant) = self.occupant(n) else {
            return Response::Refused {
                message: format!("Session {n} isn't open. Nothing was dismissed."),
            };
        };
        let (current, project) = occupant.identity();
        if current != id {
            return Response::Refused {
                message: format!(
                    "Session {n} is now {project}, not the one you meant. Nothing was stopped."
                ),
            };
        }
        let running = format!("{project} is still running. Stop it to close its card.");
        if self.dismiss(id).await {
            self.admit_waiting().await;
            Response::Accepted
        } else {
            Response::Refused { message: running }
        }
    }

    pub async fn finished(&mut self, finished: Finished) {
        let mut held = finished.held;
        let mut held_response = None;
        if let Some(entry) = self.sessions.remove(&finished.name) {
            held.extend(entry.held.into_iter().flatten());
            let ended = match &entry.events.borrow().state {
                SessionState::Ended(ended) => {
                    Some((ended.frame.clone(), ended.end.clone(), ended.folder.clone()))
                }
                SessionState::Opening
                | SessionState::Open
                | SessionState::Closing
                | SessionState::Rendering { .. } => None,
            };
            if let Some((frame, end, folder)) = ended {
                if !held.is_empty()
                    && let SessionEnd::Incomplete(reason) = &end
                {
                    held_response = Some(Response::Refused {
                        message: reason.ended_refusal(&finished.name, folder.as_deref()),
                    });
                }
                if self.dependencies.viewer.supports_cards() && entry.card == CardDisposition::Keep
                {
                    self.places.end(&finished.name);
                    self.cards.insert(
                        finished.name.clone(),
                        EndedCard {
                            project: entry.project,
                            slot: entry.slot,
                            frame,
                            end,
                            folder,
                            window_size: entry.window_size,
                        },
                    );
                } else {
                    self.leave_card(&finished.name, entry.slot, frame).await;
                }
            } else {
                self.leave_card(&finished.name, entry.slot, None).await;
            }
            if let Some(sign_ins) = entry.sign_ins
                && let Err(error) =
                    tokio::task::spawn_blocking(move || sign_ins.clear_chromium_locks()).await
            {
                tracing::warn!(%error, "could not finish removing Chromium's lock files");
            }
        }
        let tree = crate::session_project::tree_path(&self.dependencies.trees, &finished.name);
        let cleanup = tokio::task::spawn_blocking(move || match std::fs::remove_dir_all(tree) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        })
        .await;
        match cleanup {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::error!(%error, "could not remove the worktree's copy"),
            Err(error) => tracing::error!(%error, "could not finish removing the worktree's copy"),
        }
        if self.sessions.is_empty() {
            if let Err(error) = self.dependencies.compositor.remove().await {
                tracing::error!(%error,"could not disable Session Window rule");
            }
            if let Err(error) = self.dependencies.compositor.release_caught_windows().await {
                tracing::warn!(%error, "could not return a window the Session Window rule caught");
            }
        }
        if let Some(reply) = finished.reply {
            let _ = reply.send(finished.response);
        }
        if !held.is_empty() {
            let response = held_response.unwrap_or_else(|| self.unknown(&finished.name));
            for reply in held {
                let _ = reply.send(response.clone());
            }
        }
        self.admit_waiting().await;
    }
}
