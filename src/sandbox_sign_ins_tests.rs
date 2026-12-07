use super::{SandboxMode, SandboxSpec, tests::spec};
use crate::project::PersistPath;
use crate::sign_ins::{Browser, ProjectSignIns, Repository, SessionSignIns, SignInsRole};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn with_sign_ins() -> SandboxSpec {
    let mut sandbox = spec();
    sandbox.sign_ins = Some(SessionSignIns {
        folder: ProjectSignIns::new(Path::new("/data/sign-ins"), &"demo".parse().unwrap()),
        persist: vec![PersistPath::parse(".config/chromium").unwrap()],
        role: SignInsRole::Writer,
        repository: Repository::new("https://example.test/demo.git".into()),
    });
    sandbox.browser = Some(Browser::Chromium);
    sandbox
}

#[test]
fn the_session_binds_saved_sign_ins_after_its_own_binds() {
    let args = with_sign_ins().args();
    let session = args
        .windows(3)
        .position(|window| {
            window
                == [
                    "--bind",
                    "/cache/keek/sessions/demo_12-00-00",
                    "/cache/keek/sessions/demo_12-00-00",
                ]
        })
        .unwrap();
    let kept = args
        .windows(3)
        .position(|window| {
            window
                == [
                    "--bind",
                    "/data/sign-ins/demo/home/.config/chromium",
                    "/home/test/.config/chromium",
                ]
        })
        .unwrap();
    let nested = args
        .windows(4)
        .position(|window| {
            window
                == [
                    "--ro-bind",
                    "/cache/keek/sessions/demo_12-00-00/nested",
                    "/keek/nested",
                    "/keek/nested/init.sh",
                ]
        })
        .unwrap();
    assert!(session < kept && kept < nested);
}

fn modes() -> [SandboxMode<'static>; 3] {
    [
        SandboxMode::Install {
            upper: Path::new("/build/upper"),
            work: Path::new("/build/work"),
            log: Path::new("/log"),
        },
        SandboxMode::Probe {
            log: Path::new("/log"),
        },
        SandboxMode::Session,
    ]
}

#[test]
fn install_and_probe_never_see_saved_sign_ins() {
    let sandbox = with_sign_ins();
    for mode in &modes()[..2] {
        assert_eq!(sandbox.args_for(*mode), spec().args_for(*mode));
    }
}

#[test]
fn every_sandbox_sets_the_fixed_hostname() {
    let sandbox = spec();
    for mode in modes() {
        assert!(
            sandbox
                .args_for(mode)
                .windows(3)
                .any(|window| window == ["--unshare-uts", "--hostname", "keek"])
        );
    }
}

#[test]
fn the_copy_script_copies_kept_paths_into_home_before_the_keyring_seed() {
    let dir = tempfile::tempdir().unwrap();
    let mut sandbox = with_sign_ins();
    sandbox.home = dir.path().join("home");
    sandbox.session_dir = dir.path().join("session");
    fs::create_dir(&sandbox.home).unwrap();
    sandbox.prepare().unwrap();
    let nested = sandbox.session_dir.join("nested");
    let init = fs::read_to_string(nested.join("init.sh")).unwrap();
    assert!(
        init.find("/keek/nested/sign-ins.sh").unwrap()
            < init.find("/keek/nested/keyring.sh").unwrap()
    );
    let script = nested.join("sign-ins.sh");
    assert_eq!(
        fs::metadata(&script).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert!(
        fs::read_to_string(sandbox.session_dir.join("browser-flags.conf"))
            .is_ok_and(|flags| flags == "--password-store=basic\n")
    );
    let source = dir.path().join("src");
    let run = || {
        assert!(
            std::process::Command::new("bash")
                .arg(&script)
                .env("HOME", &sandbox.home)
                .env("KEEK_SIGN_INS", &source)
                .status()
                .unwrap()
                .success()
        );
    };
    run();
    assert_eq!(fs::read_dir(&sandbox.home).unwrap().count(), 0);

    let from = source.join(".config/chromium/Cookies");
    fs::create_dir_all(from.parent().unwrap()).unwrap();
    fs::write(&from, "fixture").unwrap();
    fs::set_permissions(&from, fs::Permissions::from_mode(0o600)).unwrap();
    run();
    let to = sandbox.home.join(".config/chromium/Cookies");
    assert!(fs::read_to_string(&to).is_ok_and(|content| content == "fixture"));
    assert_eq!(
        fs::metadata(to).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
