use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::play::{Launcher, PlayStart, play_at, play_in_mpv};
use crate::timeline::Millis;
use crate::viewer::evidence_open::{Evidence, OpenError, Opener};

const DIR: &str = "/v";
const VIDEO: &str = "/v/a_pass_verification.mp4";

type Call = (String, Vec<String>);

struct FakeLauncher {
    calls: RefCell<Vec<Call>>,
    fails_with: Option<ErrorKind>,
}
impl FakeLauncher {
    fn ok() -> Self {
        Self {
            calls: RefCell::default(),
            fails_with: None,
        }
    }
    fn failing(kind: ErrorKind) -> Self {
        Self {
            calls: RefCell::default(),
            fails_with: Some(kind),
        }
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }
}
impl Launcher for FakeLauncher {
    fn spawn(&self, program: &str, args: &[&str]) -> io::Result<()> {
        self.calls.borrow_mut().push((
            program.to_owned(),
            args.iter().map(|arg| (*arg).to_owned()).collect(),
        ));
        self.fails_with.map_or(Ok(()), |kind| Err(kind.into()))
    }
}

#[derive(Default)]
struct FakeOpener {
    opened: RefCell<Vec<(Evidence, PathBuf)>>,
}
impl Opener for FakeOpener {
    fn open(&self, evidence: Evidence, path: &Path, done: Box<dyn FnOnce(Result<(), OpenError>)>) {
        self.opened.borrow_mut().push((evidence, path.to_owned()));
        done(Ok(()));
    }
}

fn play(
    launcher: &FakeLauncher,
    opener: &FakeOpener,
    exists: bool,
    at: Millis,
) -> Result<(), OpenError> {
    let outcome = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    play_at(
        Path::new(VIDEO),
        at,
        move |_| exists,
        launcher,
        opener,
        move |result| *sink.borrow_mut() = Some(result),
    );
    outcome.take().expect("play_at always reports an outcome")
}

#[test]
fn play_at_starts_mpv_at_the_checks_time() {
    let launcher = FakeLauncher::ok();
    assert_eq!(
        play_in_mpv(&launcher, Path::new(VIDEO), Millis(72_500)),
        Ok(PlayStart::Mpv)
    );
    assert_eq!(
        launcher.calls(),
        vec![(
            "mpv".to_owned(),
            vec![
                "--start=72.500".to_owned(),
                "--".to_owned(),
                VIDEO.to_owned()
            ]
        )]
    );
}

#[test]
fn without_mpv_play_at_falls_back() {
    let launcher = FakeLauncher::failing(ErrorKind::NotFound);
    assert_eq!(
        play_in_mpv(&launcher, Path::new(VIDEO), Millis(0)),
        Ok(PlayStart::NoMpv)
    );
}

#[test]
fn an_mpv_that_fails_to_start_says_why() {
    let launcher = FakeLauncher::failing(ErrorKind::PermissionDenied);
    assert!(matches!(
        play_in_mpv(&launcher, Path::new(VIDEO), Millis(0)),
        Err(OpenError::VideoLaunch { .. })
    ));
}

#[test]
fn play_at_with_mpv_leaves_the_default_player_alone() {
    let (launcher, opener) = (FakeLauncher::ok(), FakeOpener::default());
    assert_eq!(play(&launcher, &opener, true, Millis(1_000)), Ok(()));
    assert!(opener.opened.borrow().is_empty());
}

#[test]
fn play_at_without_mpv_opens_the_video_from_the_start_in_the_default_player() {
    let launcher = FakeLauncher::failing(ErrorKind::NotFound);
    let opener = FakeOpener::default();
    assert_eq!(play(&launcher, &opener, true, Millis(72_500)), Ok(()));
    assert_eq!(
        *opener.opened.borrow(),
        vec![(Evidence::Video, PathBuf::from(VIDEO))]
    );
}

#[test]
fn play_at_on_a_video_that_moved_says_where_to_look_and_starts_nothing() {
    let (launcher, opener) = (FakeLauncher::ok(), FakeOpener::default());
    assert_eq!(
        play(&launcher, &opener, false, Millis(1_000)),
        Err(OpenError::VideoMoved {
            file: "a_pass_verification.mp4".into(),
            dir: DIR.into(),
        })
    );
    assert!(launcher.calls().is_empty() && opener.opened.borrow().is_empty());
}
