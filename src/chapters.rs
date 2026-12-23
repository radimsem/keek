//! Check chapters for the Verification Video. They need only the Checks, a time map and the
//! video's length, so they outlive keek's own editor (#11).

use std::path::Path;

use crate::checklist::{Check, Mark};
use crate::report::VideoTimeMap;
use crate::timeline::{CheckId, CheckOutcome, Millis};

/// Marks this close share a chapter, and a shorter tail joins the last one.
const SHORTEST: Millis = Millis(1_000);
/// omaview runs a longer title off the window instead of shortening it.
const TEXT_LIMIT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub start: Millis,
    pub end: Millis,
    pub title: String,
    /// The Checks this chapter proves. Empty for the stretch after the last Check.
    pub checks: Vec<CheckId>,
}

struct Marked<'a> {
    check: &'a Check,
    outcome: CheckOutcome,
    at: Millis,
}

#[must_use]
pub fn check_chapters(
    checks: &[Check],
    time_map: &dyn VideoTimeMap,
    length: Millis,
) -> Vec<Chapter> {
    let mut marks: Vec<_> = checks
        .iter()
        .filter_map(|check| match &check.mark {
            Mark::Outcome {
                outcome: outcome @ (CheckOutcome::Passed | CheckOutcome::Failed),
                at,
                ..
            } => Some(Marked {
                check,
                outcome: *outcome,
                at: time_map.video_time(*at),
            }),
            Mark::Outcome {
                outcome: CheckOutcome::Skipped,
                ..
            }
            | Mark::Unmarked => None,
        })
        .collect();
    marks.sort_by_key(|mark| mark.at);

    let mut chapters: Vec<Chapter> = Vec::new();
    let mut start = Millis(0);
    for group in marks.chunk_by(|a, b| b.at.0 - a.at.0 <= SHORTEST.0) {
        let marked = group.last().map_or(start, |mark| mark.at);
        // Players can't show a chapter with no length, which a mark at 0:00 would give.
        let end = if marked > start {
            marked
        } else {
            Millis(start.0 + SHORTEST.0).min(length)
        };
        chapters.push(Chapter {
            start,
            end,
            title: title(group),
            checks: group.iter().map(|mark| mark.check.id).collect(),
        });
        start = end;
    }
    if let Some(last) = chapters.last_mut() {
        if length.0.saturating_sub(last.end.0) >= SHORTEST.0 {
            chapters.push(Chapter {
                start,
                end: length,
                title: "After the last Check".into(),
                checks: Vec::new(),
            });
        } else {
            last.end = length;
        }
    }
    chapters
}

#[must_use]
pub fn chapter_start(chapters: &[Chapter], check: CheckId) -> Option<Millis> {
    chapters
        .iter()
        .find(|chapter| chapter.checks.contains(&check))
        .map(|chapter| chapter.start)
}

fn title(group: &[Marked]) -> String {
    let passed = |mark: &Marked| mark.outcome == CheckOutcome::Passed;
    let glyph = if group.iter().all(passed) {
        "✓"
    } else {
        "✗"
    };
    if let [mark] = group {
        return format!("{glyph} {}. {}", mark.check.id.0, trimmed(&mark.check.text));
    }
    let mixed = group.iter().any(passed) && !group.iter().all(passed);
    let names: Vec<_> = group
        .iter()
        .map(|mark| match (mixed, passed(mark)) {
            (false, _) => format!("#{}", mark.check.id.0),
            (true, true) => format!("#{} passed", mark.check.id.0),
            (true, false) => format!("#{} failed", mark.check.id.0),
        })
        .collect();
    format!("{glyph} {} Checks: {}", group.len(), names.join(", "))
}

fn trimmed(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= TEXT_LIMIT {
        return text;
    }
    let head: String = text.chars().take(TEXT_LIMIT).collect();
    let kept = match head.rfind(' ') {
        Some(space) => head[..space].to_owned(),
        None => head.chars().take(TEXT_LIMIT - 1).collect(),
    };
    format!("{kept}…")
}

#[must_use]
pub fn ffmetadata(chapters: &[Chapter]) -> String {
    let mut text = String::from(";FFMETADATA1\n");
    for chapter in chapters {
        text.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle=",
            chapter.start.0, chapter.end.0
        ));
        for c in chapter.title.chars() {
            if matches!(c, '=' | ';' | '#' | '\\' | '\n') {
                text.push('\\');
            }
            text.push(c);
        }
        text.push('\n');
    }
    text
}

/// Goes after the video's own `-i`, in a pass that copies the streams.
#[must_use]
pub fn mux_args(metadata: &Path) -> Vec<String> {
    let metadata = metadata.to_string_lossy();
    [
        "-f",
        "ffmetadata",
        "-i",
        &metadata,
        "-map",
        "0",
        "-map_metadata",
        "1",
        "-map_chapters",
        "1",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[cfg(test)]
#[path = "chapters_tests.rs"]
mod tests;
