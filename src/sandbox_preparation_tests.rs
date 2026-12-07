#[test]
fn preparing_a_session_writes_toggles_with_bar_off() {
    let temp = tempfile::tempdir().unwrap();
    let mut sandbox = spec();
    sandbox.home = temp.path().join("home");
    sandbox.session_dir = temp.path().join("session");
    let host = sandbox.home.join(".local/state/omarchy/toggles");
    std::fs::create_dir_all(&host).unwrap();
    std::fs::write(host.join("other"), "keep").unwrap();
    sandbox.prepare().unwrap();
    assert!(sandbox.session_dir.join("toggles/bar-off").is_file());
    assert_eq!(std::fs::read(host.join("other")).unwrap(), b"keep");
    assert_eq!(std::fs::read_dir(host).unwrap().count(), 1);
}

#[test]
fn the_nested_config_zeroes_gaps_borders_and_rounding_after_the_developers_config_loads() {
    let temp = tempfile::tempdir().unwrap();
    let mut sandbox = spec();
    sandbox.home = temp.path().join("home");
    sandbox.session_dir = temp.path().join("session");
    sandbox.prepare().unwrap();
    let config = std::fs::read_to_string(sandbox.session_dir.join("nested/hyprland.lua")).unwrap();
    let load = config.find("dofile(os.getenv(\"HOME\")").unwrap();
    let override_at = config.find("general = { gaps_in = 0, gaps_out = 0, border_size = 0 }, decoration = { rounding = 0 }").unwrap();
    assert!(load < override_at);
}

#[test]
fn preparing_a_session_makes_the_clipboard_fifo_and_its_reader() {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    let temp = tempfile::tempdir().unwrap();
    let mut sandbox = spec();
    sandbox.home = temp.path().join("home");
    sandbox.session_dir = temp.path().join("session");
    sandbox.prepare().unwrap();
    let fifo = std::fs::symlink_metadata(
        sandbox
            .session_dir
            .join(crate::takeover_clipboard::FIFO_NAME),
    )
    .unwrap();
    assert!(fifo.file_type().is_fifo());
    assert_eq!(fifo.permissions().mode() & 0o777, 0o600);
    let reader = std::fs::metadata(sandbox.session_dir.join("nested/clipboard.sh")).unwrap();
    assert_eq!(reader.permissions().mode() & 0o111, 0o111);
    let session = std::fs::read_to_string(sandbox.session_dir.join("nested/session.sh")).unwrap();
    assert!(session.contains("/keek/nested/clipboard.sh"));
}

fn run_keyring_script(home: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nested/keyring.sh");
    let status = std::process::Command::new("bash")
        .arg(script)
        .env("HOME", home)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn the_keyring_script_seeds_an_unlocked_login_keyring_in_an_empty_home() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    run_keyring_script(home.path());
    let keyrings = home.path().join(".local/share/keyrings");
    assert_eq!(
        std::fs::read_to_string(keyrings.join("login.keyring")).unwrap(),
        "[keyring]\ndisplay-name=login\nctime=0\nmtime=0\nlock-on-idle=false\nlock-after=false\n"
    );
    assert_eq!(std::fs::read_to_string(keyrings.join("default")).unwrap(), "login");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&keyrings), 0o700);
    assert_eq!(mode(&keyrings.join("login.keyring")), 0o600);
    assert_eq!(mode(&keyrings.join("default")), 0o600);
}

#[test]
fn the_keyring_script_leaves_an_existing_keyring_alone() {
    let home = tempfile::tempdir().unwrap();
    let keyrings = home.path().join(".local/share/keyrings");
    std::fs::create_dir_all(&keyrings).unwrap();
    std::fs::write(keyrings.join("default"), "other").unwrap();
    run_keyring_script(home.path());
    assert_eq!(std::fs::read_to_string(keyrings.join("default")).unwrap(), "other");
    assert!(!keyrings.join("login.keyring").exists());
}

#[test]
fn preparing_a_session_installs_the_keyring_script_ahead_of_the_session_bus() {
    let temp = tempfile::tempdir().unwrap();
    let mut sandbox = spec();
    sandbox.home = temp.path().join("home");
    sandbox.session_dir = temp.path().join("session");
    sandbox.prepare().unwrap();
    assert!(sandbox.session_dir.join("nested/keyring.sh").is_file());
    let init = std::fs::read_to_string(sandbox.session_dir.join("nested/init.sh")).unwrap();
    let seed = init.find("/keek/nested/keyring.sh").unwrap();
    assert!(seed < init.find("dbus-run-session").unwrap());
}
