use chrono::{DateTime, FixedOffset, Local};
use serde::{Deserialize, Serialize};

use crate::attempts::Attempt;
use crate::chapters::{Chapter, chapter_start};
use crate::checklist::{Check, IncompleteReason, Mark, SessionEnd};
use crate::report::VideoTimeMap;
use crate::revision::Revision;
use crate::timeline::{CheckId, CheckOutcome, Millis};

/// Session metadata in the timeline's `close` field. Timestamps use RFC 3339 with an offset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseRecord {
    pub goal: String,
    pub revision: Revision,
    pub opened_at: DateTime<FixedOffset>,
    pub ended_at: DateTime<FixedOffset>,
    pub checks: Vec<ClosedCheck>,
    pub notes: Vec<SessionNote>,
}

impl CloseRecord {
    /// Wall-clock duration, including waits and Takeovers. An end before open gives zero.
    #[must_use]
    pub fn ran(&self) -> Millis {
        let duration_ms = (self.ended_at - self.opened_at).num_milliseconds();
        Millis(u64::try_from(duration_ms).unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedCheck {
    pub id: CheckId,
    pub text: String,
    pub added: bool,
    pub outcome: Option<CheckOutcome>,
    pub comment: Option<String>,
    /// Time in the Verification Video, using the same map as the Verdict Report.
    pub video_ms: Option<Millis>,
    /// Start of the Check's chapter. `None` when it has no chapter or was filed before chapters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_ms: Option<Millis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionNote {
    Attempt { number: Attempt },
    SavedSignIns,
    StoppedFromBar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIns {
    Unused,
    Used,
}

#[must_use]
pub fn notes(end: &SessionEnd, attempt: Option<Attempt>, sign_ins: SignIns) -> Vec<SessionNote> {
    let mut notes = Vec::new();
    if let Some(number) = attempt {
        notes.push(SessionNote::Attempt { number });
    }
    match sign_ins {
        SignIns::Unused => {}
        SignIns::Used => notes.push(SessionNote::SavedSignIns),
    }
    match end {
        SessionEnd::Incomplete(IncompleteReason::StoppedFromBar) => {
            notes.push(SessionNote::StoppedFromBar);
        }
        SessionEnd::Verdict(_)
        | SessionEnd::Incomplete(
            IncompleteReason::Idle { .. }
            | IncompleteReason::OpenerLeft
            | IncompleteReason::DesktopStopped
            | IncompleteReason::HostWindowOpened
            | IncompleteReason::RecordingNotStopped
            | IncompleteReason::DaemonStopped,
        ) => {}
    }
    notes
}

pub struct CloseInputs<'a> {
    pub goal: &'a str,
    pub revision: &'a Revision,
    pub opened_at: DateTime<Local>,
    pub ended_at: DateTime<Local>,
    pub checks: &'a [Check],
    pub time_map: &'a dyn VideoTimeMap,
    pub chapters: &'a [Chapter],
    pub notes: Vec<SessionNote>,
}

#[must_use]
pub fn build(input: CloseInputs<'_>) -> CloseRecord {
    let checks = input
        .checks
        .iter()
        .map(|check| {
            let (outcome, comment, video_ms) = match &check.mark {
                Mark::Unmarked => (None, None, None),
                Mark::Outcome {
                    outcome,
                    comment,
                    at,
                } => (
                    Some(*outcome),
                    Some(comment.clone()),
                    Some(input.time_map.video_time(*at)),
                ),
            };
            ClosedCheck {
                id: check.id,
                text: check.text.clone(),
                added: check.added,
                outcome,
                comment,
                video_ms,
                chapter_ms: chapter_start(input.chapters, check.id),
            }
        })
        .collect();
    CloseRecord {
        goal: input.goal.to_owned(),
        revision: input.revision.clone(),
        opened_at: input.opened_at.fixed_offset(),
        ended_at: input.ended_at.fixed_offset(),
        checks,
        notes: input.notes,
    }
}

#[cfg(test)]
mod tests {
    use super::{CloseInputs, CloseRecord, ClosedCheck, SessionNote, SignIns, build, notes};
    use crate::attempts::Attempt;
    use crate::chapters::Chapter;
    use crate::checklist::{Check, IncompleteReason, Mark, SessionEnd, Verdict};
    use crate::report::VideoTimeMap;
    use crate::revision::Revision;
    use crate::timeline::{CheckId, CheckOutcome, Millis, SessionTimeline};
    use chrono::Local;

    fn record() -> CloseRecord {
        CloseRecord {
            goal: "Export PDF".into(),
            revision: Revision {
                branch: Some("feat/invoice-pdf".into()),
                commit: "9c0a713".into(),
                dirty: false,
            },
            opened_at: "2026-12-07T14:03:22+01:00".parse().unwrap(),
            ended_at: "2026-12-07T14:10:10+01:00".parse().unwrap(),
            checks: vec![ClosedCheck {
                id: CheckId(1),
                text: "Export matches the invoice page".into(),
                added: false,
                outcome: Some(CheckOutcome::Failed),
                comment: Some("The total is missing".into()),
                video_ms: Some(Millis(220_000)),
                chapter_ms: Some(Millis(180_000)),
            }],
            notes: vec![SessionNote::Attempt { number: Attempt(1) }],
        }
    }

    #[test]
    fn a_closed_timeline_round_trips_its_close_record() {
        let mut timeline = SessionTimeline::new(Millis(0));
        timeline.record_close(record());

        let text = serde_json::to_string(&timeline).unwrap();
        assert!(text.contains(r#""schema_version":2"#), "{text}");
        assert!(
            text.contains(r#""notes":[{"kind":"attempt","number":1}]"#),
            "{text}"
        );
        assert_eq!(
            SessionTimeline::parse(&text).unwrap().close_record(),
            Some(&record())
        );
    }

    #[test]
    fn a_check_filed_before_chapters_reads_and_writes_without_one() {
        let before =
            r#"{"id":1,"text":"a","added":false,"outcome":"passed","comment":"","video_ms":5000}"#;
        let check: ClosedCheck = serde_json::from_str(before).unwrap();
        assert_eq!(check.chapter_ms, None);
        assert_eq!(serde_json::to_string(&check).unwrap(), before);
    }

    #[test]
    fn a_version_1_timeline_still_parses_with_no_close_record() {
        let v1 = r#"{"schema_version":1,"video_lead_ms":0,"events":[]}"#;
        let timeline = SessionTimeline::parse(v1).unwrap();
        assert_eq!(timeline.close_record(), None);
        assert_eq!(serde_json::to_string(&timeline).unwrap(), v1);
    }

    struct Halves;

    impl VideoTimeMap for Halves {
        fn video_time(&self, raw: Millis) -> Millis {
            Millis(raw.0 / 2)
        }
    }

    #[test]
    fn build_maps_each_mark_to_its_verification_video_time() {
        let checks = [
            Check {
                id: CheckId(1),
                text: "First".into(),
                added: false,
                mark: Mark::Outcome {
                    outcome: CheckOutcome::Passed,
                    comment: String::new(),
                    at: Millis(10_000),
                },
            },
            Check {
                id: CheckId(2),
                text: "Second".into(),
                added: true,
                mark: Mark::Unmarked,
            },
        ];
        let fixture = record();
        let close = build(CloseInputs {
            goal: &fixture.goal,
            revision: &fixture.revision,
            opened_at: fixture.opened_at.with_timezone(&Local),
            ended_at: fixture.ended_at.with_timezone(&Local),
            checks: &checks,
            time_map: &Halves,
            chapters: &[Chapter {
                start: Millis(1_200),
                end: Millis(5_000),
                title: String::new(),
                checks: vec![CheckId(1)],
            }],
            notes: fixture.notes,
        });

        assert_eq!(close.checks[0].video_ms, Some(Millis(5_000)));
        assert_eq!(close.checks[0].chapter_ms, Some(Millis(1_200)));
        assert_eq!(close.checks[0].outcome, Some(CheckOutcome::Passed));
        assert_eq!(close.checks[0].comment.as_deref(), Some(""));
        assert_eq!(
            close.checks[1],
            ClosedCheck {
                id: CheckId(2),
                text: "Second".into(),
                added: true,
                outcome: None,
                comment: None,
                video_ms: None,
                chapter_ms: None,
            }
        );
    }

    #[test]
    fn ran_is_the_wall_clock_from_open_to_end() {
        assert_eq!(record().ran(), Millis(408_000));
    }

    #[test]
    fn notes_name_the_attempt_saved_sign_ins_and_a_stop_from_the_bar() {
        assert_eq!(
            notes(
                &SessionEnd::Incomplete(IncompleteReason::StoppedFromBar),
                Some(Attempt(2)),
                SignIns::Used,
            ),
            vec![
                SessionNote::Attempt { number: Attempt(2) },
                SessionNote::SavedSignIns,
                SessionNote::StoppedFromBar,
            ]
        );
        assert!(notes(&SessionEnd::Verdict(Verdict::Pass), None, SignIns::Unused).is_empty());
        assert!(
            notes(
                &SessionEnd::Incomplete(IncompleteReason::OpenerLeft),
                None,
                SignIns::Unused,
            )
            .is_empty()
        );
    }
}
