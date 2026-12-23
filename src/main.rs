use std::fs::{self, File};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use keek::clock::MonotonicClock;
use keek::daemon::{self, Exit, IDLE_LIMIT_ENV};
use keek::evidence::{self, EvidenceError};
use keek::history;
use keek::paths::Paths;
use keek::session_cli::{self, SessionVerb};

#[derive(Parser)]
#[command(
    version,
    about = "Verify a change on a sandboxed nested Hyprland desktop"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve MCP over stdio for one coding agent.
    Mcp,
    #[command(hide = true)]
    Edit {
        raw: PathBuf,
        timeline: PathBuf,
        out: PathBuf,
    },
    #[command(hide = true)]
    ConnectExec {
        /// Run without a compositor connection, for prepare_project's start probe.
        #[arg(long)]
        no_display: bool,
        #[arg(last = true, required = true)]
        args: Vec<String>,
    },
    /// Run the per-user daemon that `keek mcp` starts.
    Daemon,
    /// Keep or remove a Project's saved sign-ins.
    SignIns {
        #[command(subcommand)]
        command: SignInsCommand,
    },
    /// Stop or dismiss a session, or cancel a verification waiting for a place.
    Session {
        #[command(subcommand)]
        verb: SessionVerb,
    },
    /// Show past Agent Sessions on the History Workspace.
    History {
        /// Print the sessions as JSON instead of opening the window.
        #[arg(long)]
        json: bool,
        /// With --json, list only the newest N sessions, from any day.
        #[arg(long, value_name = "N", requires = "json")]
        limit: Option<usize>,
    },
}

#[derive(Subcommand)]
enum SignInsCommand {
    /// Import cookies for chosen domains from a host browser into the Project's saved sign-ins.
    Import { project: String },
    /// Delete the Project's saved sign-ins now.
    Forget { project: String },
}

fn main() -> Result<std::process::ExitCode> {
    match Cli::parse().command {
        Command::Edit { raw, timeline, out } => tokio::runtime::Runtime::new()?
            .block_on(run_edit(raw, timeline, out))
            .map(|()| std::process::ExitCode::SUCCESS),
        Command::ConnectExec { no_display, args } => {
            let (command, rest) = args
                .split_first()
                .context("Cannot start connect-exec because its command is missing. Pass a command after --.")?;
            let display = if no_display {
                keek::connect_exec::Display::None
            } else {
                keek::connect_exec::Display::Wayland
            };
            let status =
                keek::connect_exec::run(display, command, rest).map_err(anyhow::Error::msg)?;
            Ok(status)
        }
        Command::Mcp => {
            // Stdout carries MCP, so logs go to stderr.
            tracing_subscriber::fmt()
                .with_writer(std::io::stderr)
                .init();
            tokio::runtime::Runtime::new()?
                .block_on(keek::mcp::serve())
                .map(|()| std::process::ExitCode::SUCCESS)
        }
        Command::SignIns { command } => sign_ins(command),
        Command::Session { verb } => {
            let result = match Paths::from_env() {
                Ok(paths) => {
                    tokio::runtime::Runtime::new()?.block_on(session_cli::run(&paths, verb))
                }
                Err(error) => Err(error.to_string()),
            };
            Ok(match result {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(line) => {
                    let line = line.replace(['\n', '\r'], " ");
                    eprintln!("{line}");
                    std::process::ExitCode::FAILURE
                }
            })
        }
        Command::History { json: true, limit } => Ok(match print_history(limit) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                std::process::ExitCode::FAILURE
            }
        }),
        Command::History { json: false, .. } => {
            let runtime = history_runtime()?;
            let keek_root = keek_root(&runtime).map_err(|error| error.to_string());
            Ok(keek::viewer::history_app::run(
                keek_root,
                std::sync::Arc::new(keek::process::HostRunner),
                runtime,
            ))
        }
        Command::Daemon => {
            let paths = daemon_logging()?;
            let runtime = tokio::runtime::Runtime::new()?;
            let handle = runtime.handle().clone();
            let receiver_and_viewer = match keek::viewer::init() {
                Ok(()) => Some(keek::viewer::channel()),
                Err(error) => {
                    tracing::warn!(%error, "GTK could not initialise. Agent Sessions will run without Session Footers, and sessions in the rail will stay stacked on the Agents Workspace");
                    None
                }
            };
            let (viewer, receiver) = match receiver_and_viewer {
                Some((viewer, receiver)) => (viewer, Some(receiver)),
                None => (
                    std::sync::Arc::new(keek::viewer::NoopViewer)
                        as std::sync::Arc<dyn keek::viewer::Viewer>,
                    None,
                ),
            };
            let worker = std::thread::spawn(move || {
                runtime.block_on(async move {
                    let result = run_daemon(paths, viewer.clone()).await;
                    viewer.shutdown().await;
                    result
                })
            });
            if let Some(receiver) = receiver {
                keek::viewer::run(receiver, handle);
            }
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Daemon worker failed"))??;
            Ok(std::process::ExitCode::SUCCESS)
        }
    }
}

fn print_history(limit: Option<usize>) -> Result<()> {
    let runtime = history_runtime()?;
    let json = history::list_json(
        &keek_root(&runtime)?,
        chrono::Local::now().date_naive(),
        limit,
    )?;
    println!("{json}");
    Ok(())
}

fn history_runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context(
            "Cannot start History. Check available system resources, then run keek history again.",
        )
}

fn keek_root(runtime: &tokio::runtime::Runtime) -> Result<PathBuf> {
    let videos = runtime
        .block_on(evidence::videos_dir(&keek::process::HostRunner))
        .map_err(|error| match error {
            EvidenceError::Videos(reason) => anyhow::anyhow!(
                "Cannot find the videos folder ({}). Configure an absolute VIDEOS folder with xdg-user-dirs, then run keek history again.",
                reason.trim_end_matches('.')
            ),
            error @ EvidenceError::Filing { .. } => error.into(),
        })?;
    Ok(videos.join("keek"))
}

fn sign_ins(command: SignInsCommand) -> Result<std::process::ExitCode> {
    let paths = Paths::from_env()?;
    match command {
        SignInsCommand::Forget { project } => {
            println!("{}", keek::sign_ins::cli::forget(&paths, &project)?);
        }
        SignInsCommand::Import { project } => {
            let cwd = std::env::current_dir().context(
                "keek can't read the current folder. Run it from a worktree of the Project's repository",
            )?;
            let browser = std::env::var_os("HOME")
                .and_then(|home| keek::sign_ins::session_browser(std::path::Path::new(&home)));
            let target =
                tokio::runtime::Runtime::new()?.block_on(keek::sign_ins::cli::import_target(
                    &paths,
                    &project,
                    browser,
                    &cwd,
                    &keek::process::HostRunner,
                ))?;
            keek::viewer::run_standalone(target).context(
                "keek could not open the Import sign-in window. Run keek sign-ins import from your desktop session",
            )?;
        }
    }
    Ok(std::process::ExitCode::SUCCESS)
}

async fn run_edit(raw: PathBuf, timeline: PathBuf, out: PathBuf) -> Result<()> {
    let text = tokio::task::spawn_blocking(move || fs::read_to_string(timeline)).await??;
    let timeline = keek::timeline::SessionTimeline::parse(&text)?;
    // `keek edit` checks a cut by hand and writes no chapters.
    let edited = keek::editor::edit(
        &keek::process::HostRunner,
        &raw,
        &timeline,
        &[],
        &out,
        &mut |progress| {
            eprintln!(
                "Editing segment {} of {}.",
                progress.segment_index + 1,
                progress.segment_count
            )
        },
    )
    .await?;
    let segments: Vec<_> = edited
        .plan
        .segments()
        .iter()
        .map(|segment| {
            let (kind, real_ms) = match &segment.kind {
                keek::editor::SegmentKind::RealSpeed => {
                    ("real_speed", segment.end.0 - segment.start.0)
                }
                keek::editor::SegmentKind::FastForward { real_ms } => ("fast_forward", real_ms.0),
                keek::editor::SegmentKind::Takeover { real_ms } => ("takeover", real_ms.0),
            };
            serde_json::json!({
                "start_ms": segment.start,
                "end_ms": segment.end,
                "kind": kind,
                "real_ms": real_ms,
                "frames": segment.frames(),
            })
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({"output_ms": edited.plan.output_length(), "segments": segments})
    );
    Ok(())
}

fn daemon_logging() -> Result<Paths> {
    let paths = Paths::from_env()?;
    fs::create_dir_all(paths.state_dir()).context("could not create the state folder")?;
    let log = File::options()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(paths.daemon_log())
        .context("could not open the daemon log")?;
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(log)
        .init();

    Ok(paths)
}
async fn run_daemon(paths: Paths, viewer: std::sync::Arc<dyn keek::viewer::Viewer>) -> Result<()> {
    tracing::info!(
        version = keek::VERSION,
        pid = std::process::id(),
        "keek daemon starting"
    );
    match serve_daemon(&paths, viewer).await {
        Ok(exit) => {
            tracing::info!(?exit, "keek daemon exiting");
            Ok(())
        }
        Err(error) => {
            tracing::error!("keek daemon failed: {error:#}");
            Err(error)
        }
    }
}

async fn serve_daemon(
    paths: &Paths,
    viewer: std::sync::Arc<dyn keek::viewer::Viewer>,
) -> Result<Exit> {
    let idle_limit_value = std::env::var(IDLE_LIMIT_ENV).ok();
    let idle_limit = daemon::idle_limit(idle_limit_value.as_deref())?;
    Ok(daemon::run_with_viewer(paths, idle_limit, MonotonicClock, viewer).await?)
}
