#![allow(dead_code)]
mod common;
include!("common/live.rs");

// A hidden Session Window records at the host's misc:render_unfocused_fps, 15 by default, and four sessions at once measured 11.6 fps.
// A starved rail window gets one frame per 3 s still, under 1 fps.
const MIN_FPS: f64 = 5.0;

async fn frame_rate(raw: &Path) -> Result<(usize, f64)> {
    let packets = run(
        "ffprobe",
        &[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts_time",
            "-of",
            "csv=p=0",
            raw.to_str().context("recording path is not UTF-8")?,
        ],
        None,
    )
    .await?;
    let mut times: Vec<f64> = packets
        .lines()
        .filter_map(|line| line.trim().trim_end_matches(',').parse().ok())
        .collect();
    times.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (times.first(), times.last()) else {
        bail!("{} has no video frames", raw.display());
    };
    Ok((times.len(), last - first))
}

async fn session_windows() -> Result<Vec<String>> {
    let clients: Value = serde_json::from_str(&run("hyprctl", &["clients", "-j"], None).await?)?;
    Ok(clients
        .as_array()
        .into_iter()
        .flatten()
        .filter(|client| client["class"] == "aquamarine")
        .filter_map(|client| client["workspace"]["name"].as_str().map(str::to_owned))
        .collect())
}

async fn open(fixture: &Fixture, project: &str, worktree: &Path) -> Result<String> {
    let result = call(
        &fixture.client,
        "open_session",
        json!({"project":project,"worktree":worktree,"goal":"record while waiting","checks":["the fixture stays on screen"]}),
    )
    .await?;
    let name = result["session"]
        .as_str()
        .context("open_session returned no session name")?
        .to_owned();
    println!("opened {name}");
    Ok(name)
}

#[tokio::test]
#[ignore = "requires the real Hyprland desktop, pinned Cua Driver, Chromium and ffprobe"]
async fn live_sessions_opened_together_record_in_focus_and_on_the_rail() -> Result<()> {
    let _desktop = LIVE_DESKTOP.lock().await;
    let before = host_state().await?;
    let mut fixture = Fixture::start().await?;
    let result = async {
        let names = ["first", "second", "third", "fourth"];
        let mut trees = Vec::new();
        for name in names {
            trees.push(fixture.worktree(name).await?);
        }
        // Verifiers open sessions within a second or two of each other.
        let (a, b, c, d) = tokio::join!(
            open(&fixture, names[0], &trees[0]),
            open(&fixture, names[1], &trees[1]),
            open(&fixture, names[2], &trees[2]),
            open(&fixture, names[3], &trees[3]),
        );
        let mut sessions = Vec::new();
        for opened in [a, b, c, d] {
            let name = opened?;
            fixture.sessions.push(name.clone());
            sessions.push(name);
        }
        let mut workspaces = session_windows().await?;
        workspaces.sort();
        println!("Session Windows on: {workspaces:?}");
        anyhow::ensure!(
            workspaces == ["keek", "keek-rail", "keek-rail", "keek-rail"],
            "expected one Session Window in focus and three on the rail, found {workspaces:?}"
        );
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut slow = Vec::new();
        for session in &sessions {
            let records = fixture.close(session).await?;
            let (frames, seconds) = frame_rate(&records.raw).await?;
            let fps = (frames.saturating_sub(1)) as f64 / seconds.max(f64::EPSILON);
            println!("{session}: {frames} frames over {seconds:.1} s, {fps:.2} fps");
            if fps < MIN_FPS {
                slow.push(format!("{session} recorded {fps:.2} fps"));
            }
        }
        anyhow::ensure!(slow.is_empty(), "{}", slow.join("; "));
        Ok::<(), anyhow::Error>(())
    }
    .await;
    let cleanup = fixture.finish().await;
    let after = host_state().await?;
    println!("host state before={before}, after={after}");
    result?;
    anyhow::ensure!(
        before["workspace_id"] == after["workspace_id"],
        "host workspace changed"
    );
    cleanup
}
