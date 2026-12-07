mod common;

use anyhow::Result;
use common::TestEnv;

#[tokio::test]
async fn a_verb_with_no_daemon_exits_1_with_one_line() -> Result<()> {
    let env = TestEnv::new()?;
    let output = env
        .keek("session")
        .args(["stop", "1", "--id", "app_12-00-00"])
        .output()
        .await?;

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        std::str::from_utf8(&output.stderr)?,
        "keek isn't running, so it has no session to change.\n"
    );
    assert!(!env.socket().exists());
    Ok(())
}

#[tokio::test]
async fn a_verb_for_an_empty_slot_prints_the_daemons_reason() -> Result<()> {
    let env = TestEnv::new()?;
    let client = env.connect_mcp().await?;

    let stop = env
        .keek("session")
        .args(["stop", "2", "--id", "app_12-00-00"])
        .output()
        .await?;
    assert_eq!(stop.status.code(), Some(1));
    assert_eq!(
        std::str::from_utf8(&stop.stderr)?,
        "Session 2 isn't open. Nothing was stopped.\n"
    );

    let cancel = env
        .keek("session")
        .args(["cancel-wait", "7"])
        .output()
        .await?;
    assert_eq!(cancel.status.code(), Some(1));
    assert_eq!(
        std::str::from_utf8(&cancel.stderr)?,
        "No verification is waiting as 7. It may have opened already.\n"
    );

    client.cancel().await?;
    Ok(())
}
