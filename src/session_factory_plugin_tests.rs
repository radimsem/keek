use super::*;
use crate::clock::Clock;
use crate::process::ProcessError;
use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

struct FakeRunner;
impl ProcessRunner for FakeRunner {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        _: Option<&'a Path>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, ProcessError>> + Send + 'a>,
    > {
        Box::pin(async move {
            assert_eq!(program, "pacman");
            assert_eq!(args, ["-Q", "cua-hyprland-plugin"]);
            Ok("cua-hyprland-plugin 0.38.0-7".into())
        })
    }
}

struct FakeClock(Cell<Instant>);
impl Clock for FakeClock {
    fn now(&self) -> Instant {
        self.0.get()
    }
}

const WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);

fn folder(root: &Path, plugins: &str) -> SessionFolder {
    let name = "app_12-00-00".parse().unwrap();
    let folder = SessionFolder::new(root, &name);
    std::fs::create_dir_all(folder.root()).unwrap();
    std::fs::write(folder.root().join("plugins.json"), plugins).unwrap();
    std::fs::write(
        folder.root().join("hyprland-version.json"),
        r#"{"version":"0.56.2"}"#,
    )
    .unwrap();
    folder
}

async fn run_check(folder: &SessionFolder) -> (Result<(), SessionError>, usize, Duration) {
    let start = Instant::now();
    let now = Cell::new(start);
    let sleeps = Cell::new(0usize);
    let clock = FakeClock(Cell::new(start));
    let result = check_plugin_within(
        folder,
        &FakeRunner,
        &clock,
        |step| {
            let next = now.get() + step;
            now.set(next);
            clock.0.set(next);
            sleeps.set(sleeps.get() + 1);
            std::future::ready(())
        },
        WAIT,
        POLL,
    )
    .await;
    (result, sleeps.get(), now.get().duration_since(start))
}

#[tokio::test]
async fn a_plugin_that_appears_within_the_wait_allows_the_session() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    let start = Instant::now();
    let now = Cell::new(start);
    let sleeps = Cell::new(0usize);
    let clock = FakeClock(Cell::new(start));
    let plugins = folder.root().join("plugins.json");
    let result = check_plugin_within(
        &folder,
        &FakeRunner,
        &clock,
        |step| {
            let count = sleeps.get() + 1;
            sleeps.set(count);
            let next = now.get() + step;
            now.set(next);
            clock.0.set(next);
            if count == 3 {
                std::fs::write(&plugins, r#"[{"name":"cua-hyprland-plugin"}]"#).unwrap();
            }
            std::future::ready(())
        },
        WAIT,
        POLL,
    )
    .await;
    result.unwrap();
    assert_eq!(sleeps.get(), 3);
}

#[tokio::test]
async fn a_plugin_that_did_not_load_names_both_versions() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    let (result, _, elapsed) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(elapsed, WAIT);
    assert!(error.contains("0.56.2"), "{error}");
    assert!(error.contains("0.38.0-7"), "{error}");
    assert!(
        error.contains("Install matching Hyprland and plugin packages"),
        "{error}"
    );
}

#[tokio::test]
async fn an_empty_plugin_probe_reports_an_unreadable_plugin_list() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "");
    let (result, _, elapsed) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(elapsed, WAIT);
    assert!(error.contains("could not be read"), "{error}");
    assert!(error.contains("open_session"), "{error}");
    assert!(!error.contains("Install matching"), "{error}");
}

#[tokio::test]
async fn a_non_json_plugin_probe_reports_an_unreadable_plugin_list() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "hyprctl: error connecting");
    let (result, _, elapsed) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(elapsed, WAIT);
    assert!(error.contains("could not be read"), "{error}");
    assert!(error.contains("open_session"), "{error}");
    assert!(!error.contains("error connecting"), "{error}");
    assert!(!error.contains("Install matching"), "{error}");
}

#[tokio::test]
async fn a_non_array_json_plugin_probe_reports_an_unreadable_plugin_list() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), r#"{"error":"boom"}"#);
    let (result, _, elapsed) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(elapsed, WAIT);
    assert!(error.contains("could not be read"), "{error}");
    assert!(error.contains("open_session"), "{error}");
    assert!(!error.contains("Install matching"), "{error}");
}

#[tokio::test]
async fn a_loaded_plugin_allows_the_session() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), r#"[{"name":"cua-hyprland-plugin"}]"#);
    let (result, sleeps, _) = run_check(&folder).await;
    result.unwrap();
    assert_eq!(sleeps, 0);
}

#[tokio::test]
async fn probe_refuses_symlinks_and_names_the_file() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    let path = folder.root().join("plugins.json");
    std::fs::remove_file(&path).unwrap();
    symlink(root.path().join("target"), &path).unwrap();
    std::fs::write(root.path().join("target"), "[]").unwrap();
    let (result, sleeps, _) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(sleeps, 0);
    assert!(error.contains("plugins.json"), "{error}");
}

#[tokio::test]
async fn probe_refuses_fifos_and_names_the_file() {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    let path = folder.root().join("hyprland-version.json");
    std::fs::remove_file(&path).unwrap();
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    let (result, sleeps, _) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert_eq!(sleeps, 0);
    assert!(error.contains("hyprland-version.json"), "{error}");
}

#[tokio::test]
async fn plugin_refusal_only_includes_the_version_field() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    std::fs::write(
        folder.root().join("hyprland-version.json"),
        r#"{"version":"0.56.2","private":"must-not-appear"}"#,
    )
    .unwrap();
    let (result, _, _) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("0.56.2") && error.contains("0.38.0-7"),
        "{error}"
    );
    assert!(!error.contains("must-not-appear"), "{error}");
}

#[tokio::test]
async fn oversized_probe_is_bounded() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder(root.path(), "[]");
    std::fs::write(
        folder.root().join("hyprland-version.json"),
        format!(
            "{{\"version\":\"0.56.2\",\"padding\":\"{}\"}}",
            "x".repeat(70_000)
        ),
    )
    .unwrap();
    let (result, _, _) = run_check(&folder).await;
    let error = result.unwrap_err().to_string();
    assert!(error.len() < 2000, "refusal exposed oversized content");
}
