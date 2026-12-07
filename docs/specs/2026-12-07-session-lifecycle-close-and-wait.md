# Close a session from the bar, and let a fifth one wait

Approved by the developer on 2026-12-07. Mockups: board 2 and board 3a of the design canvas (https://claude.ai/artifact/3N33SN31sCB5QajMHDPBAL). Touches keek and `radimsem/omarchy-keek`.

## Why

- The Bar Widget's session list shows every session but can't end one. Dismissing an ended card or stopping a stuck session means switching to the Agents Workspace.
- With four sessions running, a fifth `open_session` is refused ("Agent Session cap 4 reached"), so a coding agent that verifies in parallel stalls and has to retry. The developer wants sessions to flow on without blocking. Stopping the oldest running session was considered and rejected: it kills a Verifier partway through and throws away its work.

## Goals

- Each card in the session list has a close button, aligned on the centre line of its first row.
- Closing an ended card dismisses it at once, as the end card's Dismiss does.
- Closing a running card asks first, inline, then stops the session and files it as an Incomplete Session.
- A fifth session while the cap is full waits for a place instead of being refused, and opens when one frees up.

## Non-goals

- Raising the cap or changing the layout of the Agents Workspace.
- Stopping a session from the Session Footer. The footer keeps its controls.

## Anti-goals

- keek stopping a session the developer didn't ask to stop.

## Design

### Close

- Card states and copy are as drawn on board 2. Running and needs-you cards show "Stop <project>?" with "The Verifier stops now and keek files the session as Incomplete, with its video so far. Its coding agent gets no Verdict." and the buttons Keep running and Stop session. Ended cards dismiss with no question.
- The close button's accessible name is "Stop <project>" on a running card and "Dismiss <project>" on an ended one.
- Stop session ends the session through the Incomplete Session path: keek stops recording, stops the sandbox, renders and files the Evidence. The Verdict Report's reason is "The developer stopped this session from the bar." The Verifier's next call, or its call in flight, returns "The developer stopped this Agent Session. Its Evidence is filed as Incomplete at <path>." and `close_session` returns the same.
- A session in a Takeover can be stopped too; the Takeover ends first, as Done would. The close button stays active during a Takeover, though the rest of the list is inert.
- Calls held when the developer stops a session, including any that arrive while it renders, are answered once the Evidence is filed. If filing fails they get "The developer stopped this Agent Session. Its Evidence was not filed."
- A session still opening (sandbox starting, install running, nothing recorded yet) can be stopped. My call: keek cancels the setup and files nothing: no Verdict Report, no `index.md` line, and it doesn't count as an attempt. The Verifier's `open_session` returns "The developer stopped this Agent Session before it opened. Nothing was recorded." The confirm copy for an opening card reads "Stop <project>? It hasn't started recording, so nothing is filed."
- The widget acts through new CLI verbs, so it never speaks the socket protocol: `keek session stop <n> --id <id>` and `keek session dismiss <n> --id <id>`. `n` is the session's number in `bar.json` and `id` is its session id, which `bar.json` gains per entry, with a new `opening` state for a session still setting up. A slot is reused as soon as a waiting session opens, so keek refuses a verb whose `id` no longer matches slot `n`: "Session <n> is now <project>, not the one you meant. Nothing was stopped." My call, to keep the anti-goal: without it, a Verifier that finishes while its confirm is open would hand its slot to the next session, and Stop would end that one. Each verb exits 0 on success and prints a one-line reason on failure.
- My call: the widget reads a failed verb's line and shows it in place of the card's confirm, in the card's text style, until the popover closes. Board 2 draws no error state, so this follows the end card's open note.

### Waiting for a place

- When `open_session` finds the cap reached by running sessions, it waits instead of refusing. Ended cards already don't count against the cap, so a queue forms only while every place holds a running session.
- Waiting sessions open first come, first served, as soon as a running session ends, is stopped, or its ended card is dismissed.
- While it waits, `open_session` sends MCP progress every 10 seconds: "Waiting for a place: 4 of 4 sessions running (0:40)". The coding agent can cancel the call, which removes it from the queue.
- After 30 minutes of waiting it is refused: "No place freed up in 30 minutes: 4 sessions are still running. Close one from the keek bar, or try again later."
- `bar.json` gains a `waiting` list, each entry with `id`, `project`, `branch` (null on a detached HEAD) and `waiting_since`. The Bar Widget shows them under "Waiting for a place" as board 3a draws them (dashed card border, outline arrow), the waited time, and a close button that cancels the wait (`keek session cancel-wait <id>`; project and branch can't tell two clones on `main` apart). The header reads "4 running · 1 waiting".
- When the developer cancels a wait from the bar, `open_session` returns: "The developer cancelled this verification from the keek bar. Don't open it again; report that the change was not verified." Its wording differs from the 30-minute refusal so the coding agent reports back instead of queueing again. My call.
- The one-session-per-worktree rule still applies. A second `open_session` for a worktree that already has a session, open or waiting, is refused as today.

## Verification

- With four running sessions, open a fifth: the call waits, reports progress, and opens when one of the four is stopped from the bar.
- Cancel a waiting call from the agent: its entry leaves `bar.json`.
- Stop a running session from the bar: its Evidence is filed as Incomplete with the stated reason, and the Verifier's next call returns the stated message.
- Close an ended card from the bar: the card leaves the Agents Workspace and `bar.json`.
- A call that waits 30 minutes is refused with the stated message. (Unit test with an injected clock.)
- `keek session stop <n> --id <old id>` after slot `n` passed to another session is refused and stops nothing.
- Cancel a wait from the bar: the agent's call returns the developer-cancel message.
- Stop a session while its install runs: nothing is filed, and the Verifier gets the stated message.

## Left to the builder

- How the registry holds the queue, within AGENTS.md's async rules: a bounded channel and every task in a `JoinHandle`.
- The new `Request` variants and the CLI verbs' module.
