# Changelog

What changed in each keek release, for a person who uses it. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Added

- New Verification Videos carry a Chapter for each passed or failed Check, so your player's timeline shows which footage proves which Check, and Play at in `keek history` starts where that footage does. A skipped Check no longer has a Play at button.

### Changed

- `keek history` now opens as one translucent split-pane window with no double border or dark outer backdrop, a hairline divider and a top-right close cross.

## 0.3.0 - 2026-12-23

### Added

- Hover or click Checked in the Session Footer to see the running session's Verification Checklist, with the Check being checked marked.
- Add the omarchy-keek Bar Widget to see open sessions in the Omarchy bar, spot a Help Request at a glance, and switch to the Agents Workspace and back.
- Stop a running session, dismiss an ended card or cancel a waiting verification from the keek bar's session list, with omarchy-keek 0.2.
- keek's notifications show the keek logo.
- The Verifier can hand routine steps to a fast Decision Model, such as TypeSafe's Jev, and keek acts only when the model is confident.
- Keep a Project signed in between sessions: list the paths to keep under `persist` in its Project Profile, then sign in once during a Takeover or use Import sign-in to copy cookies for chosen domains from your browser. `keek sign-ins forget <project>` deletes them, and keek deletes them after 30 days unused.
- See past sessions with `keek history`: each session's Verdict, goal, Checks with comments and Evidence files, filtered by Verdict or search, with Play at to jump to a Check in the video.
- Sessions you close now keep their goal, Checks and how long they ran with their Evidence, so History can show them.

### Changed

- Stop a session from the bar while it's opening to cancel setup without filing Evidence or counting an attempt.
- When four sessions are running, a new verification waits for a place and opens as soon as one frees up, instead of being refused.
- Switch sessions with Super+Ctrl+Alt+1 to Super+Ctrl+Alt+4, so Super+number keeps switching workspaces and the function row stays free. Remove the Super+1 to Super+4 snippet from your Hyprland config and add the new one from the viewer docs.
- When the Verifier added every Check, the Verdict panel and History say so once instead of tagging each Check.
- The Session Footer's Dismiss button is the same cross as the Bar Widget's, and highlights on hover.

### Fixed

- `open_session` waits up to 5 seconds for `cua-hyprland-plugin` to finish loading before refusing, distinguishes an unreadable plugin list from a missing plugin, and logs every refusal at warn level in `daemon.log`.
- When the coding agent that started keek exits, sessions other coding agents opened keep running instead of ending as incomplete.
- An "added" tag keeps its size beside a Check that wraps, instead of stretching to the Check's height.
- A rail card shows its session's shortcut only once you have added the bind, so it never names a key that does nothing.
- The Check in progress is now a blue-outlined tick with a dot in its centre, the same size as the other ticks, in place of a ring that sat off-centre.
- A long Check or comment wraps inside the Verdict panel, so the panel keeps its width and stays centred instead of stretching across the Session Window.
- A window you open on the Agents Workspace, such as the Evidence folder or a Verification Video, now covers the rail cards instead of sitting under them.
- When Open video or Open folder can't open its file, such as Evidence you moved or a video with no player set, the end card says why and what to do next, in place of doing nothing. Open video also opens the Raw Recording when keek could not render a Verification Video.
- A session whose recording fails to stop cleanly keeps its Verdict when the video still plays, instead of being filed as Incomplete. keek's log names the session on every recording warning.
- A link the app opens, such as Sign in with Google, now opens in your default browser when the session has it, otherwise Chromium or Firefox, instead of whichever app the system listed first for https.
- keek no longer crashes, ending every open session, when the pointer moves onto Checked in the Session Footer or onto a rail card.
- Agent Sessions no longer stop at a password prompt for a new keyring. Apps and browsers in the session save secrets without asking.
- A Help Request in the Session Footer shows how long it has waited before its reason, so a long reason no longer hides the wait.

## 0.2.0 - 2026-11-24

### Added

- Step away from a Takeover with the footer button or Super+Tab to use your own desktop, then click the session to resume. The Verifier keeps waiting until you press Done. Add the Super+Tab bind from the updated submap snippet in the viewer docs to use the shortcut.
- Paste text copied on your own desktop into the session during a Takeover, such as a 2FA code from your password manager. keek clears the session's clipboard when you press Done, and nothing copied in the session reaches yours.
- Watch up to four sessions at once: one in the focus slot and the others as rail cards with a still, their state and their Checks. Hover a rail card to see its goal and Checks, and click it to bring that session into focus. Add the Super+1 to Super+4 binds from the viewer docs to switch with the keyboard.

### Fixed

- The Session Footer's state text keeps its left edge when it changes, and long text is cut on the right.
- The Verifier is told when you press Done and the screen looks unchanged, so it asks for help again or skips the Check instead of treating the Help Request as answered. The Session Footer and the Verdict Report say the Help Request went unanswered.

### Changed

- A Session Window with no `window` in its Project Profile now fills its slot. The Verification Video size follows the developer's monitor, and the Verdict panel stays within the window.
- The Verifier is reminded every 8 calls to mark the Checks it has already observed, and the Session Footer rings the Check in progress, so the ticks fill in during the session.
- Four sessions can be open at once by default, up from two. Every Session Window opens at the focus slot's size, so the Verification Video is wider than before.
- Activating a Help Request notification now also brings that session into focus.

## 0.1.1 - 2026-11-15

### Fixed

- Recordings no longer start black beneath Omarchy's startup cover.
- `open_session` waits for Omarchy's startup cover to clear and refuses with a reason if it stays.
- A sandbox that fails to start reports its own log lines in the refusal.
- A missing `~/.config/hypr` or `~/.config/omarchy` is named in the refusal.
- An overlong Hyprland socket path is reported with the path and its length.
- A failed `open_session` leaves no session folder behind.
- `request_help` says the developer pressed Done and handed control back, and states the screenshot's scale.

### Changed

- The Verifier is told to mark each Check when it observes it, so the report and video point to that moment.
- The setup skill explains how to prove a browser app starts when the probe has no desktop.

## 0.1.0 - 2026-11-14

The first release. keek lets a coding agent have its change verified on a real desktop. A fresh Verifier agent uses your app like a person would, in a sandboxed nested Hyprland inside your own Omarchy session. It leaves a video and a report you can attach to the pull request.

### What it does

- Runs as a stdio MCP server, `keek mcp`, for a coding agent such as Claude Code, Codex, OpenCode, Cursor or Antigravity CLI.
- Shows each Agent Session on the `keek` workspace. The nested desktop's windows and input stay inside it.
- Lets you take control when the Verifier is stuck on something like a 2FA prompt, and blurs that Takeover in the video.
- Derives the Verdict from the Verification Checklist: Pass, Needs fixes or Partly verified.
- Files a Verification Video and a Verdict Report under `~/Videos/keek/<project>/<date>/`.
- Comes with the `keek-setup` skill, which writes a Project Profile and proves that your app starts.

### Requirements

keek runs on Omarchy only. It needs:

- Omarchy on x86_64, with its own Hyprland package.
- Omarchy's `cua-hyprland-plugin` package, which is built for one exact Hyprland version.
- Cua Driver 0.38.0. keek refuses any other version.
- Rust 1.97 or newer, to build keek.
- A coding agent that speaks MCP.

The [README](https://github.com/radimsem/keek/blob/v0.1.0/README.md#install) has the install steps.

### Known limitations

- An X11-only app can't run, because Xwayland is off in the sandbox.
- Evidence stays on your machine. keek uploads nothing, and you attach the video to the pull request by hand.
- Two Agent Sessions can be open at once by default, one per git worktree.
- During a Takeover the nested desktop types with the `us` layout, whatever your own layout is.
- A Hyprland update needs a matching `cua-hyprland-plugin` build from Omarchy before keek works again.
- keek edits the Verification Video with its own ffmpeg editor until Cua Driver can fast-forward idle time ([#11](https://github.com/radimsem/keek/issues/11)).
- keek scrubs Test Credentials from Evidence itself until it runs a Cua Driver that masks typed secrets ([#12](https://github.com/radimsem/keek/issues/12)).

Cua Driver is still pre-release, and its Hyprland support is experimental.
