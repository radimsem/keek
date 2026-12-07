use super::Browser;
use super::host::{HostProfile, firefox_install_sections, host_profiles};
use super::import::keyring_secret;
use crate::process::{ProcessError, ProcessFuture, ProcessRunner};
use std::fs;
use std::path::Path;

pub(super) struct SecretTool {
    answer: Result<&'static str, &'static str>,
}

impl SecretTool {
    pub(super) fn answering(answer: Result<&'static str, &'static str>) -> Self {
        Self { answer }
    }
}

impl ProcessRunner for SecretTool {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        _cwd: Option<&'a Path>,
    ) -> ProcessFuture<'a> {
        assert_eq!(program, "secret-tool");
        assert_eq!(
            args,
            [
                "lookup",
                "xdg:schema",
                "chrome_libsecret_os_crypt_password_v2",
                "application",
                "chromium",
            ]
        );
        let result = self
            .answer
            .map(str::to_owned)
            .map_err(|message| ProcessError::Failed {
                program: program.into(),
                message: message.into(),
            });
        Box::pin(async move { result })
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn host_profiles_list_chromium_family_and_firefox_profiles_with_the_default_browser_first() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let chromium = home.join(".config/chromium");
    write(&chromium.join("Default/Cookies"), "");
    write(&chromium.join("Profile 1/Network/Cookies"), "");
    fs::create_dir_all(chromium.join("Crashpad")).unwrap();
    write(
        &chromium.join("Local State"),
        r#"{"profile":{"info_cache":{"Default":{"name":"Person 1"}}}}"#,
    );
    let firefox = home.join(".mozilla/firefox");
    write(
        &firefox.join("profiles.ini"),
        "[Profile0]\nName=default-release\nIsRelative=1\nPath=ab12.default-release\nDefault=1\n\n[General]\nStartWithLastProfile=1\n",
    );
    write(&firefox.join("ab12.default-release/cookies.sqlite"), "");
    write(
        &home.join(".config/mimeapps.list"),
        "[Default Applications]\nx-scheme-handler/https=firefox.desktop\n",
    );

    assert_eq!(
        host_profiles(home),
        vec![
            HostProfile {
                browser: Browser::Firefox,
                name: "default-release".into(),
                folder: firefox.join("ab12.default-release"),
                default: true,
            },
            HostProfile {
                browser: Browser::Chromium,
                name: "Person 1".into(),
                folder: chromium.join("Default"),
                default: false,
            },
            HostProfile {
                browser: Browser::Chromium,
                name: "Profile 1".into(),
                folder: chromium.join("Profile 1"),
                default: false,
            },
        ]
    );
}

#[test]
fn firefox_install_sections_come_from_both_profile_roots() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    write(
        &home.join(".mozilla/firefox/profiles.ini"),
        "[InstallAAAA]\nDefault=a.default\n\n[Profile0]\nPath=a.default\n",
    );
    write(
        &home.join(".config/mozilla/firefox/profiles.ini"),
        "[General]\nVersion=2\n\n[Install4F96D1932A9F858E]\nDefault=b.default\nLocked=1\n",
    );

    assert_eq!(
        firefox_install_sections(home),
        ["InstallAAAA", "Install4F96D1932A9F858E"]
    );
}

#[tokio::test]
async fn the_keyring_secret_comes_from_secret_tool_for_that_browser() {
    let runner = SecretTool::answering(Ok("made-up-secret"));
    let secret = keyring_secret(&runner, Browser::Chromium).await.unwrap();
    assert_eq!(secret, "made-up-secret");
}

#[tokio::test]
async fn a_missing_keyring_secret_says_what_to_do() {
    for answer in [Err("exit status: 1: made-up-secret"), Ok("")] {
        let runner = SecretTool::answering(answer);
        let error = keyring_secret(&runner, Browser::Chromium)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("Chromium Safe Storage"), "{error}");
        assert!(error.contains("Unlock the keyring"), "{error}");
        assert!(!error.contains("made-up-secret"), "{error}");
    }
}
