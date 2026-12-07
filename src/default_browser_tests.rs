use super::*;
use std::path::PathBuf;

struct Machine {
    _temp: tempfile::TempDir,
    home: PathBuf,
    applications: PathBuf,
    session: PathBuf,
}

impl Machine {
    fn prepare(&self) {
        let browser = browser_id(&self.home, &self.applications);
        write(browser.as_deref(), &self.session).unwrap();
    }
}

fn machine(installed: &[&str]) -> Machine {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let applications = temp.path().join("applications");
    let session = temp.path().join("session");
    for folder in [&home.join(".config"), &applications, &session] {
        fs::create_dir_all(folder).unwrap();
    }
    for name in installed {
        fs::write(applications.join(name), "[Desktop Entry]\n").unwrap();
    }
    Machine {
        _temp: temp,
        home,
        applications,
        session,
    }
}

fn pinned(browser: &str) -> String {
    format!(
        "[Default Applications]\nx-scheme-handler/http={browser}\nx-scheme-handler/https={browser}\ntext/html={browser}\n"
    )
}

fn machine_with_firefox_default() -> Machine {
    let machine = machine(&["chatgpt.desktop", "chromium.desktop", "firefox.desktop"]);
    fs::write(
        machine.home.join(".config/mimeapps.list"),
        "[Added Associations]\nx-scheme-handler/https=chatgpt.desktop\n\n[Default Applications]\ntext/plain=nvim.desktop\nx-scheme-handler/https=firefox.desktop;chromium.desktop\n",
    )
    .unwrap();
    machine
}

#[test]
fn links_open_in_the_developers_own_browser_when_the_sandbox_has_it() {
    let machine = machine_with_firefox_default();
    machine.prepare();
    assert_eq!(
        fs::read_to_string(machine.session.join(MIMEAPPS)).unwrap(),
        pinned("firefox.desktop")
    );
}

#[test]
fn the_session_browser_is_the_one_mimeapps_names() {
    let firefox = machine_with_firefox_default();
    assert_eq!(
        browser_id(&firefox.home, &firefox.applications).as_deref(),
        Some("firefox.desktop")
    );
    let no_browser = machine(&["chatgpt.desktop"]);
    assert_eq!(browser_id(&no_browser.home, &no_browser.applications), None);
}

#[test]
fn links_open_in_chromium_when_the_developers_browser_is_outside_the_sandbox() {
    let machine = machine(&["chatgpt.desktop", "chromium.desktop", "firefox.desktop"]);
    fs::write(
        machine.home.join(".config/mimeapps.list"),
        "[Default Applications]\nx-scheme-handler/https=brave-browser.desktop\n",
    )
    .unwrap();
    machine.prepare();
    assert_eq!(
        fs::read_to_string(machine.session.join(MIMEAPPS)).unwrap(),
        pinned("chromium.desktop")
    );
}

#[test]
fn links_open_in_an_installed_browser_when_the_developer_set_no_default() {
    let machine = machine(&["chatgpt.desktop", "firefox.desktop"]);
    machine.prepare();
    assert_eq!(
        fs::read_to_string(machine.session.join(MIMEAPPS)).unwrap(),
        pinned("firefox.desktop")
    );
}

#[test]
fn a_sandbox_without_a_browser_gets_no_browser_defaults() {
    let machine = machine(&["chatgpt.desktop"]);
    machine.prepare();
    assert!(!machine.session.join(MIMEAPPS).exists());
}
