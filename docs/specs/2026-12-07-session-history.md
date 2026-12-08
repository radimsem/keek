# Session history

Approved by the developer on 2026-12-07. Mockups: boards 4a and 4b of the design canvas (https://claude.ai/artifact/3N33SN31sCB5QajMHDPBAL). Touches keek and `radimsem/omarchy-keek`.

## Why

Once a card is dismissed or replaced, the only way back to a session is the Evidence folder in `~/Videos/keek`. The developer wants to see past sessions with their Verdict, the Checks the Verifier made and how they went, and reach each Evidence file, the way the end card shows them for a session that just ended.

## Goals

- A History tab in the Bar Widget's session list for recent sessions, each with Play video and Open folder, reachable whether or not a session is open.
- A full History view on its own workspace beside the Agents Workspace: sessions grouped by day and filterable by Verdict and by search, and for the selected one its Verdict, goal, checklist with comments, and every Evidence file with its path.

## Non-goals

- A database. History reads the Evidence keek already files.
- Deleting or moving Evidence from History.
- Showing a session's start time: the day and how long it ran are shown, and the time stays in the file names (`docs/DESIGN.md`).

## Glossary

Add to `docs/GLOSSARY.md` beside Agents Workspace:

**History Workspace**: The Hyprland workspace beside the Agents Workspace that holds the full History view. It opens from the Bar Widget's History tab and holds no Session Cards. _Avoid_: history page, archive.

Update **Bar Widget** and **Bar State**: the widget shows whenever keek is installed. With no session open it is a dimmed keek glyph that opens the History tab, and `bar.json` absent means no sessions, not no widget.

## Design

### Source

- keek scans `~/Videos/keek/<project>/<date>/` for Session Timelines. History needs no running daemon: the CLI reads the files itself.
- The Session Timeline holds today only Check ids, outcomes and Raw Recording times, so keek writes more into it at close (my call, a new timeline schema version): goal, branch, commit, each Check's text and comment, each mark's time in the Verification Video, `opened_at` and `ended_at`, and notes such as attempt number. The specs for Saved Sign-ins and for closing from the bar add their notes ("saved sign-ins", "stopped from the bar") to this list when they land. History shows whatever notes a timeline has.
- A session recovered after the daemon stopped has no real end, so its Ran runs to its last timeline event and is shorter than it ran.
- "Ran" is wall-clock time from open to end, `ended_at - opened_at`, including Help Request waits and Takeovers. It is read from the timeline, so listing never probes a video. My call.
- A session filed before the new schema is listed from its file names (project, time, Verdict) and its branch, with no Ran, goal or checklist. Its detail shows the Verdict Report as text, with Open folder and Play video. The branch comes from the Verdict Report's third line, which keek writes as `Verified <branch> at <commit>`; History parses that line alone and never other report prose a developer may have edited. A line that doesn't match, or a detached HEAD, gives no branch. The commit isn't shown, as the developer decided on 2026-12-08.
- A session whose timeline can't be read is listed as "Timeline unreadable" with Open folder only.
- The last 30 days are listed. "Show older" at the foot of the list loads the next 30 days.

### Full view (board 4a)

- The Bar Widget's "Show full history" opens it, through `keek history`. It is its own GTK process on the History Workspace, a named Hyprland workspace beside the Agents Workspace, and switches the developer there. Switching back works like leaving the Agents Workspace. It needs no daemon, so sessions opening, Help Requests and Takeovers don't touch it. A second `keek history` focuses the open window. Esc or its close button closes it and returns to the workspace the developer came from.
- Left, the list: search over project, branch and Check text; Verdict filter chips (All, Pass, Needs fixes, Partly verified, Incomplete); day headings (Today, Yesterday, then "5 December"); one row per session with its Verdict glyph and word, project, branch, its notes and its Ran time.
- Right, the selected session: the Verdict panel header, goal, checklist with comments, and "Play at m:ss" on each marked Check. Then Evidence: Verification Video, Raw Recording, Verdict Report, Session Timeline and Action Log, each with its file name, size and Open. Buttons: Copy paths, Open folder, Play video.
- "Play at m:ss" opens the Verification Video in mpv at the Check's time in the video. Without mpv it opens the video from the start with the end card's opener, which can say when no player is installed. Open failures say why and what to do next, as the end card's open note does.

### Bar Widget tab (board 4b)

- The widget always shows. With no session open it is a dimmed keek glyph, and clicking it opens the popover on History. The session list has two tabs, "Open · n" and "History"; with no sessions, "Open · 0" says "No sessions open."
- History lists the last 10 sessions grouped by day, each row with Play video and Open folder, and "Show full history" at the foot.
- `--limit N` gives the newest N sessions from any day; without it the last 30 days are listed. The widget reads its list from `keek history --json --limit 10`, run when the tab opens. It never polls.

## Verification

- With Evidence for several Projects and Verdicts, `keek history --json` lists them newest first with the fields above. A folder with a broken timeline is listed as unreadable, and a session from before the new schema is listed from its file names and the branch its Verdict Report names.
- A session closed after this change has goal, Checks with comments, video mark times and `ended_at` in its timeline.
- The full view filters by Verdict and search, and Open on each file opens it.
- "Play at m:ss" starts mpv at that time.
- With no session open, the Bar Widget shows its dimmed glyph and opens on History, which lists the last 10. "Show full history" switches to the History Workspace, and Esc returns.

## Left to the builder

- The window's GTK structure and keyboard navigation.
- The History Workspace's name and how keek finds the workspace to return to.
