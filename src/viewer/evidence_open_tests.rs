use super::*;
use crate::{
    checklist::{SessionEnd, Verdict},
    ipc::SessionState,
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

const DIR: &str = "/home/dev/Videos/keek/invoices/2026-11-29";
const VIDEO: &str =
    "/home/dev/Videos/keek/invoices/2026-11-29/invoices_12-28-05_pass_verification.mp4";
const RAW: &str = "/home/dev/Videos/keek/invoices/2026-11-29/invoices_12-28-05_pass_raw.mp4";
const REPORT: &str = "/home/dev/Videos/keek/invoices/2026-11-29/invoices_12-28-05_pass_report.md";

fn ended(verification: Option<&str>, raw: Option<&str>) -> EndedSession {
    let SessionState::Ended(mut ended) =
        crate::viewer::verdict_view::tests::ended(SessionEnd::Verdict(Verdict::Pass)).state
    else {
        panic!("the fixture is an ended session")
    };
    ended.verification = verification.map(PathBuf::from);
    ended.raw = raw.map(PathBuf::from);
    ended.folder = Some(DIR.into());
    *ended
}

fn on_disk(paths: &[&str]) -> impl Fn(&Path) -> bool {
    let paths: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
    move |path| paths.contains(path)
}

#[derive(Default)]
struct FakeOpener {
    opened: RefCell<Vec<(Evidence, PathBuf)>>,
    fails_with: Option<OpenError>,
}
impl Opener for FakeOpener {
    fn open(&self, evidence: Evidence, path: &Path, done: Box<dyn FnOnce(Result<(), OpenError>)>) {
        self.opened.borrow_mut().push((evidence, path.to_owned()));
        done(self.fails_with.clone().map_or(Ok(()), Err));
    }
}

fn run(
    ended: &EndedSession,
    evidence: Evidence,
    exists: impl Fn(&Path) -> bool,
    opener: &FakeOpener,
) -> Result<(), OpenError> {
    let outcome = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    open(ended, evidence, exists, opener, move |result| {
        *sink.borrow_mut() = Some(result);
    });
    outcome.take().expect("open always reports an outcome")
}

fn run_path(
    evidence: Evidence,
    path: &str,
    exists: impl Fn(&Path) -> bool,
    opener: &FakeOpener,
) -> Result<(), OpenError> {
    let outcome = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    open_path(evidence, Path::new(path), exists, opener, move |result| {
        *sink.borrow_mut() = Some(result);
    });
    outcome.take().expect("open_path always reports an outcome")
}

#[test]
fn open_video_opens_the_verification_video_where_keek_filed_it() {
    let opener = FakeOpener::default();
    let ended = ended(Some(VIDEO), Some(RAW));
    assert_eq!(
        run(&ended, Evidence::Video, on_disk(&[VIDEO, RAW]), &opener),
        Ok(())
    );
    assert_eq!(
        *opener.opened.borrow(),
        vec![(Evidence::Video, PathBuf::from(VIDEO))]
    );
}

#[test]
fn open_video_falls_back_to_the_raw_recording_without_a_verification_video() {
    let opener = FakeOpener::default();
    let ended = ended(None, Some(RAW));
    assert_eq!(
        run(&ended, Evidence::Video, on_disk(&[RAW]), &opener),
        Ok(())
    );
    assert_eq!(
        *opener.opened.borrow(),
        vec![(Evidence::Video, PathBuf::from(RAW))]
    );
}

#[test]
fn a_moved_verification_video_is_reported_instead_of_opening_the_raw_recording() {
    let opener = FakeOpener::default();
    let ended = ended(Some(VIDEO), Some(RAW));
    assert_eq!(
        run(&ended, Evidence::Video, on_disk(&[RAW]), &opener),
        Err(OpenError::VideoMoved {
            file: "invoices_12-28-05_pass_verification.mp4".into(),
            dir: DIR.into(),
        })
    );
    assert!(opener.opened.borrow().is_empty());
}

#[test]
fn a_moved_evidence_folder_is_reported_without_launching_anything() {
    let opener = FakeOpener::default();
    let ended = ended(Some(VIDEO), Some(RAW));
    assert_eq!(
        run(&ended, Evidence::Folder, on_disk(&[]), &opener),
        Err(OpenError::FolderMoved {
            path: DIR.into(),
            parent: "/home/dev/Videos/keek/invoices".into(),
        })
    );
    assert!(opener.opened.borrow().is_empty());
}

#[test]
fn open_folder_opens_the_evidence_folder() {
    let opener = FakeOpener::default();
    let ended = ended(Some(VIDEO), None);
    assert_eq!(
        run(&ended, Evidence::Folder, on_disk(&[DIR]), &opener),
        Ok(())
    );
    assert_eq!(
        *opener.opened.borrow(),
        vec![(Evidence::Folder, PathBuf::from(DIR))]
    );
}

#[test]
fn an_opener_failure_reaches_the_caller() {
    let opener = FakeOpener {
        fails_with: Some(OpenError::NoPlayer),
        ..FakeOpener::default()
    };
    let ended = ended(Some(VIDEO), None);
    assert_eq!(
        run(&ended, Evidence::Video, on_disk(&[VIDEO]), &opener),
        Err(OpenError::NoPlayer)
    );
}

#[test]
fn a_launch_failure_names_the_reason_without_a_doubled_full_stop() {
    assert_eq!(
        launch_failure(
            Evidence::Video,
            Path::new(VIDEO),
            "Operation not supported."
        )
        .to_string(),
        "Couldn't open the video: Operation not supported. Try Open folder."
    );
}

#[test]
fn a_missing_default_app_names_xdg_mime_and_another_way_in() {
    assert_eq!(
        no_app(Evidence::Video, Path::new(VIDEO)).to_string(),
        "Couldn't open the video: no player is set for MP4. Set one with xdg-mime, or use Open folder."
    );
    assert_eq!(
        no_app(Evidence::Folder, Path::new(DIR)).to_string(),
        format!(
            "Couldn't open the folder: no file manager is set for folders. Set one with xdg-mime, or open {DIR} yourself."
        )
    );
}

#[test]
fn open_on_a_report_that_moved_says_where_to_look() {
    let opener = FakeOpener::default();
    assert_eq!(
        run_path(Evidence::File, REPORT, on_disk(&[]), &opener),
        Err(OpenError::FileMoved {
            file: "invoices_12-28-05_pass_report.md".into(),
            dir: DIR.into(),
        })
    );
    assert!(opener.opened.borrow().is_empty());
}

#[test]
fn open_on_a_report_opens_that_file() {
    let opener = FakeOpener::default();
    assert_eq!(
        run_path(Evidence::File, REPORT, on_disk(&[REPORT]), &opener),
        Ok(())
    );
    assert_eq!(
        *opener.opened.borrow(),
        vec![(Evidence::File, PathBuf::from(REPORT))]
    );
}

#[test]
fn open_on_an_action_log_that_moved_names_its_parent_folder() {
    let opener = FakeOpener::default();
    let actions = format!("{DIR}/invoices_12-28-05_pass_actions");
    assert_eq!(
        run_path(Evidence::Folder, &actions, on_disk(&[]), &opener),
        Err(OpenError::FolderMoved {
            path: actions,
            parent: DIR.into(),
        })
    );
}

#[test]
fn a_file_that_cannot_open_names_the_file_and_another_way_in() {
    assert_eq!(
        OpenError::NoApp {
            file: "a_report.md".into(),
            content_type: "text/markdown".into(),
        }
        .to_string(),
        "Couldn't open a_report.md: no app is set for text/markdown. Set one with xdg-mime, or use Open folder."
    );
    assert_eq!(
        launch_failure(
            Evidence::File,
            Path::new(REPORT),
            "Operation not supported."
        )
        .to_string(),
        "Couldn't open invoices_12-28-05_pass_report.md: Operation not supported. Try Open folder."
    );
    assert!(matches!(
        no_app(Evidence::File, Path::new(REPORT)),
        OpenError::NoApp { file, .. } if file == "invoices_12-28-05_pass_report.md"
    ));
}
