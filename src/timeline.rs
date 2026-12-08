use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::step_candidates::StepAction;
use crate::step_policy::HandBackReason;
use crate::timeline_close::CloseRecord;

const SCHEMA_VERSION: u32 = 2;

/// A time in milliseconds. Timeline events use the Raw Recording clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Millis(pub u64);

/// A Check's stable id within its Agent Session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CheckId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpOutcome {
    /// The developer took control. The Takeover starts at the Help Request's end.
    Answered,
    /// The developer pressed Done, but the screen looked unchanged.
    Unanswered,
    /// The Verifier withdrew it, or the session ended while it was open.
    Withdrawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedSpan {
    pub start_ms: Millis,
    pub end_ms: Millis,
}

/// A candidate as the Session Timeline keeps it: no element token, and a label already masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateSummary {
    pub id: String,
    pub role: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegatedOutcome {
    Acted,
    HandedBack(HandBackReason),
}

/// One `delegate_step` call. `intent` keeps `${NAME}` unsubstituted, and `probabilities`
/// holds every option the Decision Model was offered, `abstain` and `reobserve` included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DelegatedStepEvent {
    pub at_ms: Millis,
    pub intent: String,
    pub action: StepAction,
    pub candidates: Vec<CandidateSummary>,
    pub probabilities: BTreeMap<String, f64>,
    pub pick: Option<String>,
    pub outcome: DelegatedOutcome,
    pub threshold: f64,
    pub model: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimelineEvent {
    /// One forwarded tool call. `action` is true when the tool isn't marked
    /// `readOnlyHint`, so one `run_steps` call is one active span.
    Call {
        tool: String,
        action: bool,
        start_ms: Millis,
        end_ms: Millis,
        is_error: bool,
    },
    Reminder {
        at_ms: Millis,
    },
    CheckMark {
        check: CheckId,
        outcome: CheckOutcome,
        at_ms: Millis,
    },
    Takeover {
        reason: Option<String>,
        start_ms: Millis,
        end_ms: Millis,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paused: Vec<PausedSpan>,
    },
    HelpRequest {
        reason: String,
        start_ms: Millis,
        end_ms: Millis,
        outcome: HelpOutcome,
    },
    DelegatedStep(DelegatedStepEvent),
}

/// Schema version 2 adds an optional `close` record. Reading version 1 preserves its schema version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionTimeline {
    schema_version: u32,
    video_lead_ms: Millis,
    events: Vec<TimelineEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    close: Option<CloseRecord>,
}

#[derive(Debug, thiserror::Error)]
pub enum TimelineError {
    #[error("the Session Timeline is not valid JSON for this schema")]
    Json(#[from] serde_json::Error),
    #[error("Session Timeline schema version {0} is not supported")]
    UnsupportedSchema(u32),
}

impl SessionTimeline {
    /// `video_lead` is how long wf-recorder's first frame lands after `start_recording`
    /// is forwarded. It is recorded for reference: every stored time has already had it
    /// subtracted, so readers must not subtract it again.
    #[must_use]
    pub fn new(video_lead: Millis) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            video_lead_ms: video_lead,
            events: Vec::new(),
            close: None,
        }
    }

    pub fn parse(text: &str) -> Result<Self, TimelineError> {
        #[derive(Deserialize)]
        struct Version {
            schema_version: u32,
        }

        let Version { schema_version } = serde_json::from_str(text)?;
        if !matches!(schema_version, 1 | SCHEMA_VERSION) {
            return Err(TimelineError::UnsupportedSchema(schema_version));
        }
        Ok(serde_json::from_str(text)?)
    }

    #[must_use]
    pub fn video_lead(&self) -> Millis {
        self.video_lead_ms
    }

    #[must_use]
    pub fn events(&self) -> &[TimelineEvent] {
        &self.events
    }

    #[must_use]
    pub fn close_record(&self) -> Option<&CloseRecord> {
        self.close.as_ref()
    }

    pub fn record_close(&mut self, record: CloseRecord) {
        self.schema_version = SCHEMA_VERSION;
        self.close = Some(record);
    }

    #[must_use]
    pub fn span_end(&self) -> Millis {
        self.events
            .iter()
            .map(|event| match event {
                TimelineEvent::Call { end_ms, .. }
                | TimelineEvent::Takeover { end_ms, .. }
                | TimelineEvent::HelpRequest { end_ms, .. } => *end_ms,
                TimelineEvent::CheckMark { at_ms, .. } | TimelineEvent::Reminder { at_ms } => {
                    *at_ms
                }
                TimelineEvent::DelegatedStep(step) => step.at_ms,
            })
            .max()
            .unwrap_or(Millis(0))
    }

    pub fn push(&mut self, event: TimelineEvent) {
        self.events.push(event);
        self.events.sort_by_key(|event| match event {
            TimelineEvent::Call { start_ms, .. }
            | TimelineEvent::Takeover { start_ms, .. }
            | TimelineEvent::HelpRequest { start_ms, .. } => *start_ms,
            TimelineEvent::CheckMark { at_ms, .. } | TimelineEvent::Reminder { at_ms } => *at_ms,
            TimelineEvent::DelegatedStep(step) => step.at_ms,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_end_is_the_latest_time_any_event_reaches() {
        let mut timeline = SessionTimeline::new(Millis(0));
        assert_eq!(timeline.span_end(), Millis(0));
        timeline.push(TimelineEvent::Call {
            tool: "click".into(),
            action: true,
            start_ms: Millis(1000),
            end_ms: Millis(4000),
            is_error: false,
        });
        timeline.push(TimelineEvent::CheckMark {
            check: CheckId(1),
            outcome: CheckOutcome::Passed,
            at_ms: Millis(3000),
        });
        assert_eq!(timeline.span_end(), Millis(4000));
    }

    #[test]
    fn a_takeover_without_paused_spans_reads_and_writes_as_before() {
        let before = r#"{"kind":"takeover","reason":null,"start_ms":1000,"end_ms":4000}"#;
        let event: TimelineEvent = serde_json::from_str(before).unwrap();
        assert_eq!(
            event,
            TimelineEvent::Takeover {
                reason: None,
                start_ms: Millis(1000),
                end_ms: Millis(4000),
                paused: vec![],
            }
        );
        assert_eq!(serde_json::to_string(&event).unwrap(), before);
    }

    #[test]
    fn a_takeover_keeps_its_paused_spans() {
        let event = TimelineEvent::Takeover {
            reason: None,
            start_ms: Millis(1000),
            end_ms: Millis(9000),
            paused: vec![PausedSpan {
                start_ms: Millis(2000),
                end_ms: Millis(5000),
            }],
        };
        let text = serde_json::to_string(&event).unwrap();
        assert!(
            text.contains(r#""paused":[{"start_ms":2000,"end_ms":5000}]"#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<TimelineEvent>(&text).unwrap(), event);
    }
}
