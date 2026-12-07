use crate::checklist::{Check, Mark, SessionEnd};
use crate::revision::Revision;
use crate::timeline::{CheckOutcome, Millis};

pub trait VideoTimeMap {
    fn video_time(&self, raw: Millis) -> Millis;
}
pub struct IdentityTimeMap;
impl VideoTimeMap for IdentityTimeMap {
    fn video_time(&self, raw: Millis) -> Millis {
        raw
    }
}
pub struct ReportInputs<'a> {
    pub session: &'a str,
    pub goal: &'a str,
    pub revision: &'a Revision,
    pub summary: &'a str,
    pub timeline_events: &'a [crate::timeline::TimelineEvent],
    pub checks: &'a [Check],
    pub end: &'a SessionEnd,
    pub time_map: &'a dyn VideoTimeMap,
    pub video_error: Option<&'a str>,
    pub actions_error: Option<&'a str>,
    pub profile: &'a ProfileSummary,
}

/// What built the session's environment, since a commit no longer says. `[env]` keeps only its names.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProfileSummary {
    pub install: String,
    pub start: String,
    pub toolchains: Vec<ToolVersion>,
    pub env: Vec<String>,
    #[serde(default)]
    pub test_files: Vec<String>,
    #[serde(default)]
    pub test_files_more: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_sign_ins: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolVersion {
    pub tool: String,
    pub version: String,
}

impl ProfileSummary {
    pub fn new(
        profile: &crate::project::Profile,
        toolchains: &crate::toolchain::Toolchains,
    ) -> Self {
        Self {
            install: profile.install.clone(),
            start: profile.start.clone(),
            toolchains: toolchains
                .tools
                .iter()
                .map(|tool| ToolVersion {
                    tool: tool.tool.name().to_owned(),
                    version: tool.version.clone(),
                })
                .collect(),
            env: profile.env.keys().cloned().collect(),
            test_files: vec![],
            test_files_more: 0,
            saved_sign_ins: None,
        }
    }

    pub fn with_saved_sign_ins(mut self, subject: Option<String>) -> Self {
        self.saved_sign_ins = subject;
        self
    }

    pub fn with_test_files(mut self, list: &crate::test_files::TestFileList) -> Self {
        self.test_files = list.names.clone();
        self.test_files_more = list.more;
        self
    }

    pub fn masked(mut self, credentials: &crate::credentials::Credentials) -> Self {
        self.install = credentials.mask(&self.install);
        self.start = credentials.mask(&self.start);
        self.test_files = self
            .test_files
            .iter()
            .map(|name| credentials.mask(name))
            .collect();
        self
    }
}
// open_session takes the goal and Checks as free text, and a newline would break a heading,
// a list item or an index line.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}
// A code span whose fence is longer than any backtick run inside, as CommonMark requires.
fn code(text: &str) -> String {
    let text = one_line(text);
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    if longest == 0 {
        return format!("`{text}`");
    }
    let fence = "`".repeat(longest + 1);
    format!("{fence} {text} {fence}")
}
pub fn render(input: &ReportInputs<'_>) -> String {
    let revision = input.revision;
    let commit = revision.commit.get(..7).unwrap_or(&revision.commit);
    let branch = revision.branch.as_deref().unwrap_or("detached HEAD");
    let dirty = if revision.dirty {
        " + uncommitted changes"
    } else {
        ""
    };
    let mut text = format!(
        "# {}\n\nVerified {branch} at {commit}{dirty}\n\nAgent Session: {}\n\n## Verification Checklist\n\n",
        one_line(input.goal),
        input.session
    );
    for check in input.checks {
        let added = if check.added { " (added)" } else { "" };
        let mark = match &check.mark {
            Mark::Unmarked => "Not marked".into(),
            Mark::Outcome {
                outcome,
                comment,
                at,
            } => {
                let outcome = match outcome {
                    CheckOutcome::Passed => "Passed",
                    CheckOutcome::Failed => "Failed",
                    CheckOutcome::Skipped => "Skipped",
                };
                let seconds = input.time_map.video_time(*at).0 / 1000;
                let comment = if comment.trim().is_empty() {
                    String::new()
                } else {
                    format!(": {comment}")
                };
                format!("{outcome} at {}:{:02}{comment}", seconds / 60, seconds % 60)
            }
        };
        text.push_str(&format!(
            "- {}. {}{added}: {mark}\n",
            check.id.0,
            one_line(&check.text)
        ));
    }
    let mut takeovers = String::new();
    use crate::title_card::clock;
    for (span, card) in crate::title_card::title_cards(input.timeline_events) {
        let at = clock(input.time_map.video_time(span.start));
        let ending = |reason: &str| {
            let period = if reason.ends_with('.') { "" } else { "." };
            format!(": {}{period}", one_line(reason))
        };
        let line = match &card {
            crate::title_card::TitleCard::Takeover { in_control, reason } => format!(
                "the developer stepped in and was in control for {}{}",
                clock(*in_control),
                reason.as_deref().map_or_else(|| ".".to_owned(), ending)
            ),
            crate::title_card::TitleCard::Answered {
                waited,
                in_control,
                reason,
            } => format!(
                "the developer answered a Help Request after {} and was in control for {}{}",
                clock(*waited),
                clock(*in_control),
                ending(reason)
            ),
            crate::title_card::TitleCard::Unanswered {
                waited,
                in_control,
                reason,
            } => format!(
                "a Help Request waited {}, then the developer pressed Done after {} with the screen looking unchanged, so it may not be answered{}",
                clock(*waited),
                clock(*in_control),
                ending(reason)
            ),
            crate::title_card::TitleCard::Withdrawn { waited, reason } => format!(
                "a Help Request waited {} and was withdrawn{}",
                clock(*waited),
                ending(reason)
            ),
        };
        takeovers.push_str(&format!("- At {at} in the video, {line}\n"));
    }
    if !takeovers.is_empty() {
        text.push_str("\n## Takeovers\n\n");
        text.push_str(&takeovers);
    }
    let (acted, handed_back) = delegated_counts(input.timeline_events);
    if acted + handed_back > 0 {
        text.push_str(&format!(
            "\n## Delegated Steps\n\n- Delegated: {}\n- Acted: {acted}\n- Handed back: {handed_back}\n",
            acted + handed_back
        ));
    }
    let profile = input.profile;
    // A recovered session from before Project Profiles has no start command.
    if !profile.start.is_empty() {
        let install = if profile.install.is_empty() {
            "none".to_owned()
        } else {
            code(&profile.install)
        };
        let toolchains = if profile.toolchains.is_empty() {
            "the sandbox's /usr/bin".to_owned()
        } else {
            profile
                .toolchains
                .iter()
                .map(|tool| format!("{} {}", tool.tool, tool.version))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let env = if profile.env.is_empty() {
            "none".to_owned()
        } else {
            profile.env.join(", ")
        };
        let mut files = if profile.test_files.is_empty() {
            "none".to_owned()
        } else {
            profile
                .test_files
                .iter()
                .map(|name| code(name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if profile.test_files_more > 0 {
            files.push_str(&format!(" and {} more", profile.test_files_more));
        }
        text.push_str(&format!(
            "\n## Project Profile\n\n- Install: {install}\n- Start: {}\n- Toolchains: {toolchains}\n- Environment: {env}\n- Test Files: {files}\n",
            code(&profile.start)
        ));
    }
    if !input.summary.trim().is_empty() {
        text.push_str(&format!("\n## Verifier summary\n\n{}\n", input.summary));
    }
    match input.end {
        SessionEnd::Verdict(v) => text.push_str(&format!("\n## Verdict\n\n{v}\n")),
        SessionEnd::Incomplete(reason) => text.push_str(&format!(
            "\n## Incomplete Session\n\n{}\n",
            reason.sentence()
        )),
    }
    if let Some(error) = input.video_error {
        text.push_str(&format!(
            "\n## Verification Video\n\n{}\n\nThe Check and Takeover times above are positions in the Raw Recording.\n",
            one_line(error)
        ));
    }
    if let Some(error) = input.actions_error {
        text.push_str(&format!("\n## Action Log\n\n{}\n", one_line(error)));
    }
    text.push_str("\nTimes come from the Session Timeline, not from actions/.\n");
    if let Some(subject) = &input.profile.saved_sign_ins {
        text.push_str(&format!(
            "\n{}\n",
            crate::sign_ins::words::evidence_line(&one_line(subject))
        ));
    }
    text
}
fn delegated_counts(events: &[crate::timeline::TimelineEvent]) -> (usize, usize) {
    use crate::timeline::{DelegatedOutcome, TimelineEvent};
    events
        .iter()
        .fold((0, 0), |(acted, handed_back), event| match event {
            TimelineEvent::DelegatedStep(step) => match step.outcome {
                DelegatedOutcome::Acted => (acted + 1, handed_back),
                DelegatedOutcome::HandedBack(_) => (acted, handed_back + 1),
            },
            TimelineEvent::Call { .. }
            | TimelineEvent::Reminder { .. }
            | TimelineEvent::CheckMark { .. }
            | TimelineEvent::Takeover { .. }
            | TimelineEvent::HelpRequest { .. } => (acted, handed_back),
        })
}
pub fn index_line(
    date: &str,
    time: &str,
    revision: &Revision,
    end: &SessionEnd,
    goal: &str,
    links: &[(&str, String)],
) -> String {
    let goal = one_line(goal);
    let links = links
        .iter()
        .map(|(label, path)| format!("[{label}]({path})"))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "{date} {time} | {} | {} | {} | {goal} | {links}\n",
        revision.branch.as_deref().unwrap_or("detached HEAD"),
        revision.commit.get(..7).unwrap_or(&revision.commit),
        end.label()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_says_an_unanswered_help_request_may_not_be_answered() {
        use crate::timeline::{HelpOutcome, TimelineEvent};

        let rendered = render(&ReportInputs {
            session: "s",
            goal: "g",
            revision: &Revision {
                branch: None,
                commit: "abc".into(),
                dirty: false,
            },
            summary: "",
            timeline_events: &[
                TimelineEvent::HelpRequest {
                    reason: "2FA code.".into(),
                    start_ms: Millis(1000),
                    end_ms: Millis(284_000),
                    outcome: HelpOutcome::Unanswered,
                },
                TimelineEvent::Takeover {
                    reason: Some("2FA code.".into()),
                    start_ms: Millis(284_000),
                    end_ms: Millis(306_000),
                    paused: vec![],
                },
            ],
            checks: &[],
            end: &SessionEnd::Verdict(crate::checklist::Verdict::Pass),
            time_map: &IdentityTimeMap,
            actions_error: None,
            video_error: None,
            profile: &ProfileSummary::default(),
        });

        assert!(
            rendered.contains(concat!(
                "- At 0:01 in the video, a Help Request waited 4:43, then the developer ",
                "pressed Done after 0:22 with the screen looking unchanged, ",
                "so it may not be answered: 2FA code.\n"
            )),
            "{rendered}"
        );
    }

    #[test]
    fn the_report_counts_delegated_acted_and_handed_back_steps() {
        use crate::step_policy::HandBackReason;
        use crate::timeline::{DelegatedOutcome, DelegatedStepEvent, TimelineEvent};

        let step = |at: u64, outcome: DelegatedOutcome| {
            TimelineEvent::DelegatedStep(DelegatedStepEvent {
                at_ms: Millis(at),
                intent: "click Sign in".into(),
                action: crate::step_candidates::StepAction::Click,
                candidates: vec![],
                probabilities: Default::default(),
                pick: None,
                outcome,
                threshold: 0.9,
                model: "jev-fixture".into(),
                latency_ms: 12,
            })
        };
        let events = [
            step(1000, DelegatedOutcome::Acted),
            step(
                2000,
                DelegatedOutcome::HandedBack(HandBackReason::Abstained),
            ),
            step(3000, DelegatedOutcome::Acted),
        ];
        let rendered = render(&ReportInputs {
            session: "s",
            goal: "g",
            revision: &Revision {
                branch: None,
                commit: "abc".into(),
                dirty: false,
            },
            summary: "",
            timeline_events: &events,
            checks: &[],
            end: &SessionEnd::Verdict(crate::checklist::Verdict::Pass),
            time_map: &IdentityTimeMap,
            actions_error: None,
            video_error: None,
            profile: &ProfileSummary::default(),
        });

        assert!(
            rendered
                .contains("\n## Delegated Steps\n\n- Delegated: 3\n- Acted: 2\n- Handed back: 1\n"),
            "{rendered}"
        );
    }

    #[test]
    fn a_report_from_a_session_with_saved_sign_ins_ends_with_the_warning() {
        let rendered = render(&ReportInputs {
            session: "s",
            goal: "g",
            revision: &Revision {
                branch: None,
                commit: "abc".into(),
                dirty: false,
            },
            summary: "",
            timeline_events: &[],
            checks: &[],
            end: &SessionEnd::Verdict(crate::checklist::Verdict::Pass),
            time_map: &IdentityTimeMap,
            actions_error: None,
            video_error: None,
            profile: &ProfileSummary::default()
                .with_saved_sign_ins(Some("claude.ai and anthropic.com".into())),
        });
        assert!(
            rendered.trim_end().ends_with("Ran with saved sign-ins for claude.ai and anthropic.com. The video may show your account and its conversations, so watch it before you attach it to a pull request."),
            "{rendered}"
        );
    }

    #[test]
    fn a_report_without_saved_sign_ins_has_no_warning() {
        let rendered = render(&ReportInputs {
            session: "s",
            goal: "g",
            revision: &Revision {
                branch: None,
                commit: "abc".into(),
                dirty: false,
            },
            summary: "",
            timeline_events: &[],
            checks: &[],
            end: &SessionEnd::Verdict(crate::checklist::Verdict::Pass),
            time_map: &IdentityTimeMap,
            actions_error: None,
            video_error: None,
            profile: &ProfileSummary::default(),
        });
        assert!(!rendered.contains("saved sign-ins"), "{rendered}");
    }

    #[test]
    fn a_journal_profile_without_saved_sign_ins_still_reads() {
        let summary: ProfileSummary =
            serde_json::from_str(r#"{"install":"","start":"x","toolchains":[],"env":[]}"#).unwrap();
        assert_eq!(summary.saved_sign_ins, None);
    }

    #[test]
    fn a_project_profile_summary_saved_before_test_files_loads_with_none() {
        let summary: ProfileSummary =
            serde_json::from_str(r#"{"install":"","start":"run","toolchains":[],"env":[]}"#)
                .unwrap();
        assert!(summary.test_files.is_empty());
        assert_eq!(summary.test_files_more, 0);
    }

    #[test]
    fn a_test_file_name_that_holds_a_secret_credential_value_is_masked_in_the_summary() {
        let credentials = crate::credentials::Credentials::parse(
            std::path::Path::new("app.env"),
            "PASSWORD=made-up-password",
        )
        .unwrap();
        let summary = ProfileSummary::default()
            .with_test_files(&crate::test_files::TestFileList {
                names: vec!["docs/made-up-password.pdf".into()],
                more: 2,
            })
            .masked(&credentials);
        assert_eq!(summary.test_files, ["docs/[masked].pdf"]);
        assert_eq!(summary.test_files_more, 2);
    }
}
