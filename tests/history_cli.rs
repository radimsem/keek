use std::process::Command;

#[test]
fn limit_without_json_is_refused() {
    let output = Command::new(env!("CARGO_BIN_EXE_keek"))
        .args(["history", "--limit", "3"])
        .output()
        .unwrap();

    assert!(matches!(output.status.code(), Some(code) if code != 0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--json"), "{stderr}");
}
