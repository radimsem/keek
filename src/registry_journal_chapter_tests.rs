use super::*;

/// Renders any recording as five seconds of video. The rest goes to the shared fake.
struct RenderingRunner(Runner);
impl ProcessRunner for RenderingRunner {
    fn output<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        cwd: Option<&'a Path>,
    ) -> crate::process::ProcessFuture<'a> {
        match program {
            "fc-match" => Box::pin(async { Ok("JetBrains Mono|/fonts/mono.ttf".into()) }),
            "ffprobe" if args.contains(&"stream=width,height") => {
                Box::pin(async { Ok("640x480".into()) })
            }
            "ffprobe" => Box::pin(async { Ok("5".into()) }),
            "ffmpeg" => Box::pin(async move {
                if let Some(out) = args.last().filter(|out| out.ends_with(".mp4")) {
                    std::fs::write(out, b"video").unwrap();
                }
                Ok(String::new())
            }),
            _ => self.0.output(program, args, cwd),
        }
    }
}

#[tokio::test]
async fn a_recovered_session_files_its_checks_with_their_chapters() {
    let mut h = Harness::new(1);
    let name = h.open(h.worktree("chapter-recovery")).await;
    h.mark(&name).await;
    let folder = h.registry.dependencies.sessions_dir.join(name.to_string());
    std::fs::write(folder.join("recording.mp4"), b"raw").unwrap();
    stop_without_filing(&mut h).await;
    h.registry.dependencies.runner =
        Arc::new(RenderingRunner(Runner(h.directory.path().join("videos"))));
    recover(&mut h).await;
    let filed = h
        .directory
        .path()
        .join("videos/keek/app/2026-01-15")
        .join(format!("{name}_incomplete_timeline.json"));
    let filed =
        crate::timeline::SessionTimeline::parse(&std::fs::read_to_string(filed).unwrap()).unwrap();
    let check = &filed.close_record().expect("a close record").checks[0];
    assert_eq!(check.chapter_ms, Some(crate::timeline::Millis(0)));
}
