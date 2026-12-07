use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::Result;
use tempfile::TempDir;

/// A throwaway HOME with its XDG folders, and no display, so no test can open a window.
struct Home {
    dir: TempDir,
}

impl Home {
    fn new() -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("keek").tempdir()?;
        fs::create_dir_all(dir.path().join("run"))?;
        Ok(Self { dir })
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn sign_ins(&self, project: &str) -> PathBuf {
        self.data().join("keek/sign-ins").join(project)
    }

    fn keek(&self, args: &[&str]) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_keek"))
            .args(args)
            .env_clear()
            .env("HOME", self.dir.path())
            .env("XDG_DATA_HOME", self.data())
            .env("XDG_CONFIG_HOME", self.dir.path().join("config"))
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .current_dir(self.dir.path())
            .output()?)
    }
}

fn fill(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder.join("home/.config/chromium/Default"))?;
    fs::write(
        folder.join("home/.config/chromium/Default/Cookies"),
        "made-up",
    )?;
    fs::write(
        folder.join("sign-ins.json"),
        r#"{"repository":"https://example.test/o/app.git","last_used":"2026-12-07T10:00:00Z"}"#,
    )?;
    Ok(())
}

#[test]
fn forget_deletes_the_projects_saved_sign_ins_and_exits_0() -> Result<()> {
    let home = Home::new()?;
    fill(&home.sign_ins("app"))?;

    let first = home.keek(&["sign-ins", "forget", "app"])?;
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(
        String::from_utf8(first.stdout)?,
        "Deleted the saved sign-ins of app.\n"
    );
    assert!(!home.sign_ins("app").exists(), "the folder is still there");

    let second = home.keek(&["sign-ins", "forget", "app"])?;
    assert_eq!(second.status.code(), Some(0), "{second:?}");
    assert_eq!(
        String::from_utf8(second.stdout)?,
        "app has no saved sign-ins.\n"
    );
    Ok(())
}

#[test]
fn forget_refuses_a_project_name_that_names_another_folder() -> Result<()> {
    let home = Home::new()?;
    let outside = home.data().join("keek/x");
    fill(&outside)?;

    let output = home.keek(&["sign-ins", "forget", "../x"])?;
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(outside.join("sign-ins.json").exists(), "../x was deleted");
    Ok(())
}

#[test]
fn import_of_a_project_without_a_profile_exits_1_and_names_the_setup_skill() -> Result<()> {
    let home = Home::new()?;

    let output = home.keek(&["sign-ins", "import", "app"])?;
    let stderr = String::from_utf8(output.stderr)?;
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("`keek-setup` skill"), "{stderr}");
    assert!(!stderr.contains("GTK"), "{stderr}");
    Ok(())
}
