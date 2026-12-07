# Saved Sign-ins are per Project folders bound into the session

Agent Sessions start signed out because the session `HOME` is a tmpfs, and a Project without a test account needs a Takeover to sign in every time. keek therefore keeps a Project's sign-in state in `~/.local/share/keek/sign-ins/<project>/`, mode 0700, and binds the paths its Project Profile lists under `persist` into the session `HOME`. The developer fills it by signing in during a Takeover or by importing cookies for chosen domains from a host browser.

## Considered Options

- A shared keyring for every sandbox. It helps only apps that use libsecret, adds a daemon and an unlock step, and lets one Project's App Under Test read every other Project's tokens.
- Importing every cookie from the developer's browser into each session. No sign-in at all, but every account in that browser is open to the Verifier and visible in Evidence.
- Encrypting the folder with a key in the host keyring. Safer at rest, but more code, and the host keyring must be unlocked before a session can open. The folder sits beside the developer's own browser profile, which is not encrypted either.
- Binding the host's own app or browser profile. Rejected outright: a sandboxed app must never hold the developer's host session.

## Consequences

- Saved Sign-ins hold live tokens for the developer's real accounts in plain files. keek deletes a Project's folder after 30 days unused, and `keek sign-ins forget <project>` deletes it at once.
- A Project's folder is bound only into worktrees of the repository it was made in, because a coding agent can open a session under any Project name and set its `start`. A session from another repository starts signed out.
- Import writes into whichever browser the session opens, so keek writes both the Chromium family's cookie store and Firefox's.
- Only the first running session of a Project writes back. A concurrent session gets a copy that is discarded at close.
- The Probe and install sandboxes never see Saved Sign-ins.
- A session with Saved Sign-ins tells its Verifier it may be signed in to a real account, and its Verdict Report says it ran with them.
- A Verifier never imports and never signs in to a real account. Import and the first sign-in stay the developer's.
