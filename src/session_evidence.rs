use crate::attempts::{self, Attempt};
use crate::chapters::Chapter;
use crate::checklist::{Mark, SessionEnd, Verdict};
use crate::editor::{EditError, Edited};
use crate::report::{IdentityTimeMap, ReportInputs, VideoTimeMap};
use crate::session::Actor;
use crate::timeline::{Millis, SessionTimeline};
use crate::timeline_close::{self, CloseInputs, SignIns};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Inputs {
    pub folder: PathBuf,
    pub project: String,
    pub name: String,
    pub started: chrono::DateTime<chrono::Local>,
    pub ended: chrono::DateTime<chrono::Local>,
    pub sign_ins: SignIns,
    pub goal: String,
    pub revision: crate::revision::Revision,
    pub profile: crate::report::ProfileSummary,
    pub checks: Vec<crate::checklist::Check>,
    pub credentials: crate::credentials::Credentials,
    pub action_log: crate::evidence::ActionLog,
    pub actions_error: Option<String>,
}
impl Inputs {
    pub fn at_end(actor: &Actor, elapsed: Millis) -> Self {
        Self {
            folder: actor.folder.root().to_owned(),
            project: actor.project.clone(),
            name: actor.name.to_string(),
            started: actor.started,
            ended: actor.started + chrono::TimeDelta::milliseconds(elapsed.0 as i64),
            sign_ins: match &actor.sign_ins {
                Some(_) => SignIns::Used,
                None => SignIns::Unused,
            },
            goal: actor.goal.clone(),
            revision: actor.revision.clone(),
            profile: crate::report::ProfileSummary::new(&actor.profile, &actor.toolchains)
                .with_test_files(&actor.test_files.list)
                .masked(&actor.credentials),
            checks: actor.checklist.checks().to_vec(),
            credentials: actor.credentials.clone(),
            action_log: crate::evidence::ActionLog::File,
            actions_error: None,
        }
    }
}

fn next_attempt(videos: &Path, project: &str, branch: Option<&str>) -> Option<Attempt> {
    let index = videos.join("keek").join(project).join("index.md");
    let text = match std::fs::read_to_string(index) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return None,
    };
    attempts::count(&text, branch).map(|number| Attempt(number.0 + 1))
}

pub async fn file(
    input: Inputs,
    end: SessionEnd,
    videos: Result<PathBuf, String>,
    summary: String,
    edited: Result<Edited, EditError>,
    timeline: &SessionTimeline,
) -> Result<Value, String> {
    let (failure, mut value) = match &end {
        SessionEnd::Verdict(verdict) => (
            format!("The Verdict is {verdict}, but its Evidence was not filed."),
            json!({"verdict":verdict.to_string()}),
        ),
        SessionEnd::Incomplete(reason) => (
            "The Incomplete Session's Evidence was not filed.".into(),
            json!({"incomplete":reason.sentence()}),
        ),
    };
    let edit_error = edited.as_ref().err().map(ToString::to_string);
    let report_error = edit_error.clone();
    let Inputs {
        folder,
        project,
        name: session,
        started,
        ended,
        sign_ins,
        goal,
        revision,
        profile,
        checks,
        credentials,
        action_log,
        actions_error,
    } = input;
    let check_values: Vec<_> = checks
        .iter()
        .map(|c| {
            let (outcome, comment) = match &c.mark {
                Mark::Unmarked => (None, None),
                Mark::Outcome {
                    outcome, comment, ..
                } => (Some(outcome), Some(comment)),
            };
            json!({"id":c.id,"text":c.text,"added":c.added,"outcome":outcome,"comment":comment})
        })
        .collect();
    let mut timeline = timeline.clone();
    let (filed, actions_error) = tokio::task::spawn_blocking(move || {
        let identity = IdentityTimeMap;
        let (time_map, chapters): (&dyn VideoTimeMap, &[Chapter]) = match &edited {
            Ok(edited) => (&edited.plan, &edited.chapters),
            Err(_) => (&identity, &[]),
        };
        if let Ok(videos) = &videos {
            let attempt = if matches!(end, SessionEnd::Verdict(Verdict::NeedsFixes)) {
                next_attempt(videos, &project, revision.branch.as_deref())
            } else {
                None
            };
            timeline.record_close(timeline_close::build(CloseInputs {
                goal: &goal,
                revision: &revision,
                opened_at: started,
                ended_at: ended,
                checks: &checks,
                time_map,
                chapters,
                notes: timeline_close::notes(&end, attempt, sign_ins),
            }));
            // Write the close record before scrubbing so its metadata is masked too.
            let temporary = folder.join("timeline.json.tmp");
            serde_json::to_vec_pretty(&timeline)
                .map_err(std::io::Error::from)
                .and_then(|bytes| crate::session_folder::write_new(&temporary, &bytes))
                .and_then(|()| std::fs::rename(temporary, folder.join("timeline.json")))
                .map_err(|error| {
                    format!("Could not write the Session Timeline in {}. {error}. Check the session folder before retrying.", folder.display())
                })?;
        }
        let actions_error = crate::credential_scrub::scrub_folder(&credentials, &folder)
            .err()
            .map(|error| {
                format!(
                    "The Action Log was not filed because Test Credentials could not be removed. {error} The Action Log stays in the session folder at {}. Check and delete it.",
                    folder.display()
                )
            }).or(actions_error);
        let action_log = if actions_error.is_some() {
            crate::evidence::ActionLog::Withhold
        } else {
            action_log
        };
        let videos = videos?;
        crate::evidence::file(
            &folder,
            &videos,
            &project,
            &session,
            started,
            action_log,
            &ReportInputs {
                timeline_events: timeline.events(),
                session: &session,
                goal: &goal,
                revision: &revision,
                summary: &summary,
                checks: &checks,
                end: &end,
                time_map,
                video_error: report_error.as_deref(),
                actions_error: actions_error.as_deref(),
                profile: &profile,
            },
        ).map(|filed| (filed, actions_error)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{failure} {e}"))?;
    let video_error = edit_error.map(|error| {
        let filed_recording = if filed.raw.is_some() {
            "The Raw Recording is filed with the other Evidence."
        } else {
            "No Raw Recording was available; the other Evidence is filed."
        };
        format!("{error} {filed_recording}")
    });
    value["checks"] = json!(check_values);
    value["evidence"] = json!(filed);
    if let Some(error) = video_error {
        tracing::error!(%error);
        value["video_error"] = json!(error);
    }
    if let Some(error) = actions_error {
        value["actions_error"] = json!(error);
    }
    Ok(value)
}
