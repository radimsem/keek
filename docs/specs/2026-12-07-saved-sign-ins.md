# Saved Sign-ins

Approved by the developer on 2026-12-07. Mockups: boards 1a to 1c of the design canvas (https://claude.ai/artifact/3N33SN31sCB5QajMHDPBAL). Decision record: [ADR 0018](../adr/0018-saved-sign-ins-per-project.md). Background: `docs/handoff-2026-12-02-sign-in-that-survives-sessions.md`.

## Why

Every Agent Session starts signed out, because the session `HOME` is a tmpfs. A Project with no test account, such as `claude-desktop`, needs a Takeover with a browser round trip and a second factor in every session. Three sessions on 2026-12-02 each needed one. Test Credentials don't cover this: an OAuth or SSO sign-in has nothing to type, and the developer's real password must never be a Test Credential.

## Goals

- A Project can keep its sign-in state between Agent Sessions, so a later session starts signed in.
- The developer can fill that state from a host browser, importing cookies only for the domains they pick, with the Omarchy default browser selected first.
- A Verifier never signs in to a real account and never imports.
- Evidence from a session that used saved sign-ins says so.

## Non-goals

- Signing in a desktop app from browser cookies alone. Electron and native apps keep their own token, so a desktop Project still needs one sign-in, a Takeover, after which Saved Sign-ins keep it. Import speeds the browser step of that sign-in.
- Sharing sign-ins across Projects.
- Encrypting Saved Sign-ins at rest.
- Importing local storage, passwords or history. Cookies only.

## Anti-goals

- A sandbox that holds the developer's host session: keek never binds the host's own app or browser profile.
- One Project's App Under Test reading another Project's tokens.

## Glossary

Add to `docs/GLOSSARY.md` under Project:

**Saved Sign-ins**: The sign-in state a Project keeps between its Agent Sessions: the paths its Project Profile lists under `persist`, such as a browser profile, a keyring and an app's config. The developer fills them by signing in during a Takeover or by importing cookies from a host browser. _Avoid_: Project State, profile, session cache.

## Design

### Storage

- `~/.local/share/keek/sign-ins/<project>/`, mode 0700, one folder per path the Project keeps, owned by the developer.
- The Project Profile gains `persist = [".config/chromium", ".local/share/keyrings", ".config/Claude"]`, paths relative to `HOME`. No key, or an empty list, keeps today's fully ephemeral session.
- A path must be relative, stay inside `HOME` after normalising, not be `.cache`, `.config` or `.local` or a parent of them, since those hold keek's own session config, and not overlap another listed path. `set_project_profile` refuses anything else with a message naming the path.
- The keek-setup skill proposes `persist` when it writes a profile for an app that signs in, and always lists `.local/share/keyrings` alongside, because the keyring seed (PR #119) leaves an existing keyring alone. PR #119 lands before this work.

### Bound to a repository

- Saved Sign-ins belong to the repository they were made in, not only to the Project name. Any agent can name any Project and set its `start`, so the name alone would hand one Project's tokens to another repository's code.
- When a Project's folder is first filled, keek records the worktree's repository: its `origin` URL, or its main checkout path when it has no remote. Later sessions bind the folder only into worktrees of that repository.
- A session from another repository opens without Saved Sign-ins, and `open_session` says why: "This Project's saved sign-ins belong to <repository>, so this session starts signed out. Run `keek sign-ins forget <project>` to start them again from this repository."

### Binding

- The Agent Session binds each kept folder read-write over its path in the session `HOME`, after the existing binds. The Probe and install sandboxes never bind Saved Sign-ins.
- One writer per Project. The first running session of a Project binds the folders read-write. A session that opens while another session of the same Project runs gets a copy taken at open, in its tmpfs `HOME`, and the copy is discarded at close. `open_session` tells its Verifier that sign-in changes in this session are not kept.
- Chromium's `SingletonLock` names the host. The session sets a fixed hostname, so the lock from a crashed session reads as stale rather than as another machine's.

### Import

- The picker (board 1a) lists the host browsers keek finds: Chromium, Chrome, Brave, Edge and Firefox profiles. The Omarchy default browser, read as `src/default_browser.rs` already does, is selected first and tagged "Omarchy default".
- It lists the domains with cookies in the chosen profile, with cookie count and last use, a filter field, and checkboxes. Nothing is picked by default.
- Reading: Chromium-family cookies are decrypted on the host with the key the browser keeps in the host keyring ("Chrome Safe Storage" and its siblings). Firefox cookies are read from `cookies.sqlite`. A copy of the database is read, never the live file.
- Writing follows the sandbox's browser: the one the session opens, as `src/default_browser.rs` picks it (the developer's default when installed, else Chromium, else Firefox). keek knows each browser's profile path in the session `HOME` (`.config/chromium`, `.config/google-chrome`, `.config/BraveSoftware/Brave-Browser`, `.config/microsoft-edge`, `.config/mozilla/firefox` or `.mozilla/firefox`; Firefox makes the first in an empty `HOME`) and writes into that profile when `persist` lists it. Cookies from any host browser go into either store: the Chromium family's `Cookies` database or Firefox's `cookies.sqlite`.
- My call: the sandbox's Chromium-family browser runs with `--password-store=basic`, so keek writes cookies with the browser's fixed fallback key and needs no key from the saved keyring. Saved Sign-ins are plain files at rest already (ADR 0018).
- The picker opens from two places (board 1b):
  - **Footer:** an "Import sign-in" secondary button in the Session Footer of every running session whose Project has a non-empty `persist`. It is disabled, with the reasons below, when import can't run.
  - **Help Request:** the same button beside Take control while a Help Request is open. Both open the same picker.
- Import into a running session needs the sandbox browser closed, because a running browser holds its cookie database and keeps cookies in memory. My call: while it runs, the picker's Import button is disabled with "Close <browser> in this session to import. Take control to close it." The developer closes it during a Takeover, imports, and the next start of the browser is signed in.
- A session working on a discarded copy (another session of the Project holds the folder) shows the button disabled with "Another session of <project> holds its saved sign-ins. Import there, or after it ends." My call.
- A Project whose `persist` lacks the sandbox browser's profile path shows the footer button disabled, with "Add <profile path> to persist in the Project Profile to import sign-ins." as its tooltip and in the picker, naming that browser's path.
- CLI: `keek sign-ins import <project>` opens the same picker outside a session. Into an empty folder it records the repository of the current directory's worktree. `keek sign-ins forget <project>` deletes the Project's folder at once.

### Expiry

- A store that doesn't exist yet is created. An imported cookie without an expiry is kept for 24 hours.

### Last use

- Each Project's folder records its last use. At daemon start, keek deletes Saved Sign-ins unused for 30 days and logs which.

### The Verifier and Evidence

- When a session binds Saved Sign-ins, `open_session` adds a notice: the session may be signed in to a real account, it must not change account data or settings, and it must not sign in or out.
- The Verdict panel and the Verdict Report end with: "Ran with saved sign-ins for <domains or paths>. The video may show your account and its conversations, so watch it before you attach it to a pull request." (board 1c). No outcome colour.
- The Session Footer's Verdict detail ends with "· saved sign-ins".

## Verification

- Sign in once through a Takeover in a Project with `persist` set. Close. Open a new session: the app starts signed in with no Takeover.
- Import `claude.ai` from Chromium into a Project, open a session, and open claude.ai in the sandbox browser: it is signed in.
- With a session running, open a second session of the same Project: it starts signed in, its Verifier is told changes are not kept, and nothing it changes reaches the folder.
- `keek sign-ins forget <project>`: the next session starts signed out.
- A Project without `persist` leaves no folder under `~/.local/share/keek/sign-ins/`.
- Open a session of the same Project from a worktree of another repository: it starts signed out, and `open_session` gives the stated reason.
- With Firefox as the sandbox browser, import `claude.ai` from Chromium: Firefox in the session is signed in.
- A folder with a last use 31 days ago is gone after a daemon start.

## Left to the builder

- The module split, the picker's GTK structure and the cookie decryption crate, within AGENTS.md's dependency rule.
- How the last-use time is stored.
