use crate::daemon_client::{ConnectError, RequestError, connect_existing};
use crate::ipc::{IpcError, Request, Response, WaitId};
use crate::paths::Paths;
use crate::session_folder::SessionName;

const UNKNOWN_ANSWER: &str = "The keek daemon gave an answer this keek doesn't know. Update keek.";

#[derive(clap::Subcommand)]
pub enum SessionVerb {
    /// Stop session <n> and file it as Incomplete.
    Stop {
        n: usize,
        #[arg(long)]
        id: SessionName,
    },
    /// Dismiss session <n>'s ended card.
    Dismiss {
        n: usize,
        #[arg(long)]
        id: SessionName,
    },
    /// Cancel a verification waiting for a place.
    CancelWait { id: u64 },
}

pub fn request(verb: SessionVerb) -> Request {
    match verb {
        SessionVerb::Stop { n, id } => Request::StopSession { n, id },
        SessionVerb::Dismiss { n, id } => Request::DismissSession { n, id },
        SessionVerb::CancelWait { id } => Request::CancelWait { id: WaitId(id) },
    }
}

pub fn outcome(response: Response) -> Result<(), String> {
    match response {
        Response::Accepted => Ok(()),
        Response::Refused { message } => Err(message),
        Response::Status(_)
        | Response::Tools(_)
        | Response::Opened { .. }
        | Response::CheckAdded { .. }
        | Response::CheckMarked { .. }
        | Response::ToolResult(_)
        | Response::Closed(_)
        | Response::WatchEnded
        | Response::ShuttingDown
        | Response::ShutdownRefused { .. }
        | Response::ProfileWritten { .. }
        | Response::Prepared(_) => Err(UNKNOWN_ANSWER.to_owned()),
    }
}

pub async fn run(paths: &Paths, verb: SessionVerb) -> Result<(), String> {
    let daemon = connect_existing(paths).await.map_err(|error| {
        if let ConnectError::Request(error) = error {
            request_error(error)
        } else {
            error.to_string()
        }
    })?;
    outcome(daemon.request(request(verb)).await.map_err(request_error)?)
}

fn request_error(error: RequestError) -> String {
    match error {
        // Protocol errors can contain the message body.
        RequestError::Unexpected(_) | RequestError::Ipc(IpcError::Json(_)) => {
            UNKNOWN_ANSWER.to_owned()
        }
        RequestError::DaemonGone => {
            "The keek daemon closed the connection. Try the command again.".to_owned()
        }
        RequestError::Ipc(IpcError::Io(_)) | RequestError::Cancelled => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionVerb, outcome, request};
    use crate::ipc::{Request, Response, WaitId};

    #[test]
    fn an_accepted_verb_succeeds() {
        assert_eq!(outcome(Response::Accepted), Ok(()));
    }

    #[test]
    fn a_refused_verb_returns_the_daemons_message() {
        assert_eq!(
            outcome(Response::Refused {
                message: "x".to_owned(),
            }),
            Err("x".to_owned())
        );
    }

    #[test]
    fn cancel_wait_sends_the_waiting_verifications_id() {
        assert_eq!(
            request(SessionVerb::CancelWait { id: 3 }),
            Request::CancelWait { id: WaitId(3) }
        );
    }
}
