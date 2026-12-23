use std::path::Path;
use std::sync::Mutex;

use super::{Edited, edit, edit_incomplete};
use crate::checklist::{Check, IncompleteReason, Mark};
use crate::process::{ProcessFuture, ProcessRunner};
use crate::timeline::{CheckId, CheckOutcome, Millis, SessionTimeline};

/// Renders a five second recording and keeps the join's arguments and chapter metadata.
#[derive(Default)]
struct Runner {
    join: Mutex<Vec<String>>,
    metadata: Mutex<Option<String>>,
}
impl ProcessRunner for Runner {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        _: Option<&'a Path>,
    ) -> ProcessFuture<'a> {
        Box::pin(async move {
            Ok(if program == "fc-match" {
                "JetBrains Mono|/fonts/mono.ttf"
            } else if args.contains(&"stream=width,height") {
                "640x480"
            } else {
                "5"
            }
            .into())
        })
    }
    fn stream<'a>(
        &'a self,
        _: &'a str,
        args: &'a [&'a str],
        _: &'a mut (dyn FnMut(&str) + Send),
    ) -> ProcessFuture<'a> {
        Box::pin(async move {
            if args.contains(&"concat") {
                *self.join.lock().unwrap() = args.iter().map(|arg| (*arg).to_owned()).collect();
                *self.metadata.lock().unwrap() = args
                    .iter()
                    .find(|arg| arg.ends_with("chapters.ffmeta"))
                    .map(|path| std::fs::read_to_string(path).unwrap());
            }
            if !args.contains(&"null") {
                std::fs::write(args.last().unwrap(), b"video").unwrap();
            }
            Ok(String::new())
        })
    }
}

fn check(outcome: CheckOutcome, at: u64) -> Check {
    Check {
        id: CheckId(1),
        text: "Total is right".into(),
        added: false,
        mark: Mark::Outcome {
            outcome,
            comment: String::new(),
            at: Millis(at),
        },
    }
}

async fn render(runner: &Runner, checks: &[Check], ending: Option<IncompleteReason>) -> Edited {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("raw.mp4");
    std::fs::write(&raw, b"raw").unwrap();
    let out = dir.path().join("verification.mp4");
    let timeline = SessionTimeline::new(Millis(0));
    match &ending {
        Some(reason) => {
            edit_incomplete(runner, &raw, &timeline, checks, &out, &mut |_| {}, reason).await
        }
        None => edit(runner, &raw, &timeline, checks, &out, &mut |_| {}).await,
    }
    .unwrap()
}

#[tokio::test]
async fn the_join_copies_the_streams_and_adds_the_check_chapters() {
    let runner = Runner::default();
    let edited = render(&runner, &[check(CheckOutcome::Passed, 3_000)], None).await;
    let join = runner.join.lock().unwrap();
    assert!(join.windows(2).any(|v| v == ["-c", "copy"]), "{join:?}");
    assert!(join.windows(2).any(|v| v == ["-map_chapters", "1"]));
    assert!(
        join.iter().position(|v| v == "concat") < join.iter().position(|v| v == "ffmetadata"),
        "the video is input 0 and the chapters input 1"
    );
    assert_eq!(
        runner.metadata.lock().unwrap().as_deref(),
        Some(crate::chapters::ffmetadata(&edited.chapters).as_str())
    );
    let ends: Vec<_> = edited.chapters.iter().map(|c| c.end).collect();
    assert_eq!(ends, [Millis(3_000), Millis(5_000)]);
}

#[tokio::test]
async fn an_incomplete_videos_chapters_reach_the_end_of_its_title_card() {
    let runner = Runner::default();
    let edited = render(
        &runner,
        &[check(CheckOutcome::Failed, 5_000)],
        Some(IncompleteReason::DesktopStopped),
    )
    .await;
    let last = edited.chapters.last().unwrap();
    assert_eq!(last.title, "After the last Check");
    assert_eq!((last.start, last.end), (Millis(5_000), Millis(7_000)));
    assert_eq!(edited.length, Millis(7_000));
}

#[tokio::test]
async fn a_video_with_no_passed_or_failed_check_joins_without_chapter_metadata() {
    let runner = Runner::default();
    let edited = render(
        &runner,
        &[check(CheckOutcome::Skipped, 3_000)],
        Some(IncompleteReason::DesktopStopped),
    )
    .await;
    assert!(edited.chapters.is_empty());
    let join = runner.join.lock().unwrap();
    assert!(join.iter().any(|v| v == "concat"));
    assert!(!join.iter().any(|v| v == "ffmetadata"), "{join:?}");
}
