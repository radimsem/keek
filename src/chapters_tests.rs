use std::path::Path;

use super::{Chapter, chapter_start, check_chapters, ffmetadata, mux_args};
use crate::checklist::{Check, Checklist, Mark};
use crate::report::{IdentityTimeMap, VideoTimeMap};
use crate::timeline::{CheckId, CheckOutcome, Millis};

use CheckOutcome::{Failed, Passed, Skipped};

fn check(id: u32, text: &str, outcome: CheckOutcome, at: u64) -> Check {
    Check {
        id: CheckId(id),
        text: text.into(),
        added: false,
        mark: Mark::Outcome {
            outcome,
            comment: String::new(),
            at: Millis(at),
        },
    }
}

fn spans(checks: &[Check], length: u64) -> Vec<(u64, u64, String)> {
    check_chapters(checks, &IdentityTimeMap, Millis(length))
        .into_iter()
        .map(|chapter| (chapter.start.0, chapter.end.0, chapter.title))
        .collect()
}

fn title(text: &str) -> String {
    spans(&[check(1, text, Passed, 5_000)], 5_000)
        .remove(0)
        .2
        .strip_prefix("✓ 1. ")
        .unwrap()
        .to_owned()
}

#[test]
fn chapters_run_from_the_previous_mark_in_video_order() {
    let checks = [
        check(1, "Sign in", Passed, 6_000),
        check(2, "Open a cell", Passed, 57_000),
        check(3, "Export shows a toast", Failed, 27_000),
    ];
    assert_eq!(
        spans(&checks, 57_000),
        [
            (0, 6_000, "✓ 1. Sign in".to_owned()),
            (6_000, 27_000, "✗ 3. Export shows a toast".to_owned()),
            (27_000, 57_000, "✓ 2. Open a cell".to_owned()),
        ]
    );
}

#[test]
fn chapter_times_are_verification_video_times() {
    struct Halves;
    impl VideoTimeMap for Halves {
        fn video_time(&self, raw: Millis) -> Millis {
            Millis(raw.0 / 2)
        }
    }
    let chapters = check_chapters(
        &[check(1, "a", Passed, 10_000), check(2, "b", Passed, 20_000)],
        &Halves,
        Millis(10_000),
    );
    assert_eq!(chapter_start(&chapters, CheckId(1)), Some(Millis(0)));
    assert_eq!(chapter_start(&chapters, CheckId(2)), Some(Millis(5_000)));
}

#[test]
fn skipped_and_unmarked_checks_get_no_chapter() {
    let mut unmarked = check(4, "Never reached", Passed, 0);
    unmarked.mark = Mark::Unmarked;
    let checks = [
        check(1, "Sign in", Passed, 6_000),
        check(2, "Needs a printer", Skipped, 9_000),
        check(3, "Sign out", Passed, 12_000),
        unmarked,
    ];
    let chapters = check_chapters(&checks, &IdentityTimeMap, Millis(12_000));
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[1].start, Millis(6_000));
    assert_eq!(chapter_start(&chapters, CheckId(2)), None);
    assert_eq!(chapter_start(&chapters, CheckId(4)), None);
}

#[test]
fn a_session_with_no_passed_or_failed_check_has_no_chapters() {
    assert_eq!(spans(&[check(1, "a", Skipped, 5_000)], 60_000), []);
    assert_eq!(spans(&[], 60_000), []);
}

#[test]
fn a_re_marked_check_has_one_chapter_at_its_final_mark() {
    let mut checklist = Checklist::new(vec!["Total is right".into()]);
    let failed = "The total is missing".to_owned();
    checklist
        .mark(CheckId(1), Failed, failed, Millis(4_000))
        .unwrap();
    checklist
        .mark(CheckId(1), Passed, String::new(), Millis(9_000))
        .unwrap();
    assert_eq!(
        spans(checklist.checks(), 9_000),
        [(0, 9_000, "✓ 1. Total is right".to_owned())]
    );
}

#[test]
fn marks_within_a_second_share_a_chapter() {
    let burst = |third| {
        [
            check(1, "a", Passed, 16_000),
            check(2, "b", Passed, 53_000),
            check(3, "c", third, 54_000),
        ]
    };
    assert_eq!(
        spans(&burst(Passed), 54_000)[1],
        (16_000, 54_000, "✓ 2 Checks: #2, #3".to_owned())
    );
    assert_eq!(
        spans(&burst(Failed), 54_000)[1].2,
        "✗ 2 Checks: #2 passed, #3 failed"
    );
    let apart = [check(1, "a", Passed, 5_000), check(2, "b", Passed, 6_001)];
    assert_eq!(spans(&apart, 6_001).len(), 2);
    let failed = [check(1, "a", Failed, 5_000), check(2, "b", Failed, 5_000)];
    assert_eq!(spans(&failed, 5_000)[0].2, "✗ 2 Checks: #1, #2");
    let chapters = check_chapters(&burst(Failed), &IdentityTimeMap, Millis(54_000));
    assert_eq!(chapter_start(&chapters, CheckId(3)), Some(Millis(16_000)));
}

#[test]
fn long_check_text_ends_at_a_word_within_100_characters() {
    let exact = "ž".repeat(100);
    assert_eq!(title(&exact), exact);
    let words = "slovo ".repeat(17);
    assert_eq!(title(&words), format!("{}…", ["slovo"; 16].join(" ")));
    assert_eq!(
        title(&"ž".repeat(101)),
        format!("{}…", "ž".repeat(99)),
        "one long word is cut inside it"
    );
    let boundary = format!("{} {}", "a".repeat(99), "b".repeat(20));
    assert_eq!(title(&boundary), format!("{}…", "a".repeat(99)));
    assert_eq!(title("two\nlines"), "two lines");
}

#[test]
fn a_tail_of_a_second_gets_its_own_chapter_and_a_shorter_one_extends_the_last() {
    let checks = [check(1, "a", Passed, 5_000)];
    assert_eq!(
        spans(&checks, 6_000),
        [
            (0, 5_000, "✓ 1. a".to_owned()),
            (5_000, 6_000, "After the last Check".to_owned()),
        ]
    );
    assert_eq!(spans(&checks, 5_999), [(0, 5_999, "✓ 1. a".to_owned())]);
}

#[test]
fn a_check_marked_at_the_very_start_still_gets_a_chapter_with_a_length() {
    let checks = [check(1, "a", Passed, 0), check(2, "b", Passed, 5_000)];
    assert_eq!(
        spans(&checks, 5_000),
        [
            (0, 1_000, "✓ 1. a".to_owned()),
            (1_000, 5_000, "✓ 2. b".to_owned()),
        ]
    );
    assert_eq!(spans(&checks[..1], 400), [(0, 400, "✓ 1. a".to_owned())]);
}

#[test]
fn ffmetadata_lists_each_chapter_with_its_title_escaped() {
    let chapter = |start, end, title: &str| Chapter {
        start: Millis(start),
        end: Millis(end),
        title: title.into(),
        checks: vec![],
    };
    assert_eq!(
        ffmetadata(&[
            chapter(0, 5_000, r"✓ 1. a=b; #c \d"),
            chapter(5_000, 6_000, "After the last Check"),
        ]),
        ";FFMETADATA1\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=5000\ntitle=✓ 1. a\\=b\\; \\#c \\\\d\n\
         [CHAPTER]\nTIMEBASE=1/1000\nSTART=5000\nEND=6000\ntitle=After the last Check\n"
    );
}

#[test]
fn mux_args_take_the_streams_from_the_video_and_the_chapters_from_the_metadata() {
    assert_eq!(
        mux_args(Path::new("parts/chapters.ffmeta")),
        [
            "-f",
            "ffmetadata",
            "-i",
            "parts/chapters.ffmeta",
            "-map",
            "0",
            "-map_metadata",
            "1",
            "-map_chapters",
            "1"
        ]
    );
}
