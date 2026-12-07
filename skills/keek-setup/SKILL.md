---
name: keek-setup
description: Write a keek Project Profile and prove it starts the app. Use before a Project's first open_session, when open_session refuses for a missing or invalid Project Profile, or when its install or start fails.
---

# keek setup

A Project Profile tells keek how to install and start a Project's App Under Test in a sandbox on this machine. You write it with `set_project_profile` and try it with `prepare_project`. keek detects nothing itself: every value comes from what you read in the repository.

## Steps

1. **Read the repository.** Find what installs it and what starts it: the lockfile (`package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `uv.lock`, `poetry.lock`), the `package.json` scripts or `Makefile` targets, version files (`.nvmrc`, `.node-version`, `.tool-versions`, `rust-toolchain.toml`, `.python-version`, the `engines` and `packageManager` fields), the README's run instructions, and `.env.example` or `docker-compose.yml` for the variables and services the app expects. Done when you can name the install command, the start command, each pinned toolchain version, every variable the app reads, and every host service it connects to.
2. **Write the profile** with `set_project_profile(project, profile, credentials?)`, choosing values with the rules below. Done when it returns the written TOML. A refusal names the key and the reason; fix that key and call again.
3. **Prove it** with `prepare_project(project, worktree)`. Done when the reply has `start.state` `running` and `start_log` shows the app ready, such as a listening line. When `start` launches a browser, `exited` is expected because the probe has no desktop: `start_log` must show the server ready, such as a listening line, before the browser fails for the missing display. An `exited` with no ready line is still a failure. Otherwise read `install_log`, `start_log` and the refusal, change the profile in step 2, and call again. A cancelled `prepare_project` keeps building; call it again to join the same build.
4. **Report** to the developer the Test Credential names `set_project_profile` listed as `missing`, and the host services the app needs running, such as a database in Docker. When the app needs a sample input uploaded, tell the developer to place it in `~/.config/keek/projects/<project>.files/`.
5. **Offer the Verification section.** Ask the developer whether to add the section below to the repository's agent file, and write it only on a yes. Done when the file names the Project or the developer declined.

## Profile format

The profile is one TOML table. Only `start` is required. `set_project_profile` takes the same keys as JSON.

```toml
install = "pnpm install --frozen-lockfile"
start = "pnpm dev --host 127.0.0.1 --port 5173"
ports = [5432]
persist = [".config/chromium", ".local/share/keyrings"]

[toolchain]
node = "24"
pnpm = "9"

[env]
APP_ENV = "test"
DATABASE_URL = "postgres://app@127.0.0.1:5432/app_test"

[window]
width = 1280
height = 800
```

## Verification section

The section tells every agent working in the repository which Project to name and when to verify. Without it each agent picks its own Project name, and a new name has no Project Profile.

```markdown
## Verification

- keek Projects in this repository: `<project>` (`<path>`).
- Verify with keek when a change alters what a person sees or does in the running app. When you skip it, say so and why.
- When keek refuses for a missing or invalid Project Profile, load the `keek-setup` skill.
- Put the Verdict and each Check's outcome in the pull request, and tell the developer the Verification Video's path to attach.
```

- Write it to `AGENTS.md` when that exists, otherwise to the agent file the repository has, such as `CLAUDE.md` or `GEMINI.md`, otherwise to a new `AGENTS.md`. A `CLAUDE.md` that only imports `AGENTS.md` stays as it is.
- Replace `<project>` with the Project name you passed to `set_project_profile`, and `<path>` with the folder of its app, or `.` for the whole repository.
- When the file already has the section, add or update this Project in its first line, such as `` `shop-web` (`apps/web`), `shop-admin` (`apps/admin`) ``, and leave the other lines as they are.

## Rules

- **install** runs once per Project Layer with `bash -c` from the worktree root. Only its writes inside the worktree are kept, such as `node_modules`, `.venv` or `target`; HOME and `/tmp` are thrown away. Use the lockfile's frozen install: `npm ci`, `pnpm install --frozen-lockfile`, `yarn install --immutable`, `uv sync --frozen`, `cargo build --locked`. Leave it out when nothing needs installing. It has 20 minutes and has internet access.
- **start** runs in every Agent Session from the worktree root and keeps running. Bind the app to `127.0.0.1`, because the Session's browser runs in the same sandbox. A command that builds and then serves belongs in `start`; only the dependency install belongs in `install`. A script it calls is an ordinary repository file.
- **Browser**: when `start` opens the App Under Test in Chromium, disable its password manager before launching it. An Agent Session starts from a fresh HOME unless `persist` keeps the profile, so after a sign-in Chromium otherwise offers to save the password in a bubble with the username over the page. Use one of these recipes, replacing `<url>` with the app's URL. For a page that must be exactly `window`, such as a phone layout, use the kiosk app variant:

  ```sh
  mkdir -p "$HOME/.config/chromium/Default" && { [ -f "$HOME/.config/chromium/Default/Preferences" ] || printf '%s' '{"credentials_enable_service":false,"profile":{"password_manager_enabled":false}}' > "$HOME/.config/chromium/Default/Preferences"; } && exec chromium --enable-logging=stderr --ozone-platform=wayland --kiosk --app=<url> --no-first-run --no-default-browser-check --password-store=basic
  ```

  For an app that redirects after sign-in and needs the Verifier to type a URL, use the address-bar variant. Its page is `window` less Chromium's tab strip and toolbar:

  ```sh
  mkdir -p "$HOME/.config/chromium/Default" && { [ -f "$HOME/.config/chromium/Default/Preferences" ] || printf '%s' '{"credentials_enable_service":false,"profile":{"password_manager_enabled":false}}' > "$HOME/.config/chromium/Default/Preferences"; } && exec chromium --enable-logging=stderr --ozone-platform=wayland --no-first-run --no-default-browser-check --password-store=basic <url>
  ```

- **toolchain** pins `node`, `rust`, `python`, `pnpm` and `yarn`, using the version the repository's own files name, such as `"24"` from an `.nvmrc` of `24` or `"1.90.0"` from `rust-toolchain.toml`. keek installs each pin once into a read-only store and puts it on `PATH`. Without a pin the sandbox uses `/usr/bin`, whose version may differ from what the repository expects.
- **env** holds non-secret values for both install and start, such as `APP_ENV` or a local service URL. The Verifier can read them, and a change rebuilds the Project Layer. keek refuses the names it sets itself, such as `HOME`, `PATH`, `DISPLAY` and those starting `KEEK_`, `XDG_` or `WAYLAND_`, and the refusal names the one to remove.
- **Test Credentials** hold test-only usernames, passwords, tokens and keys. Copy them with `credentials: { "source": "<absolute path to the repository's .env>", "names": ["TEST_USER", "TEST_PASSWORD"] }`. keek copies the values into its own file and returns only the names; you never see a value, and the Verifier types `${TEST_USER}` or `${TEST_PASSWORD}`. Copied values are masked in results. If a username is an ordinary word that masking would blank out of the report, ask the developer to add the line `# keek: public TEST_USER` to `~/.config/keek/projects/<project>.env`; only the developer can make a credential public. Passwords, tokens and keys stay secret. A credential and an `[env]` entry with the same name: the credential wins.
- **Test Files**: the developer, not `set_project_profile`, places sample inputs in `~/.config/keek/projects/<project>.files/`. Every Agent Session of the Project sees them read-only at `/keek/files`. Git-ignored worktree files stay absent, so do not point a Check at one or add an untracked folder as a workaround.
- **ports** lists host loopback ports to forward into the sandbox, so the app reaches a host service such as Postgres on `127.0.0.1:5432`. An Agent Session blocks the LAN, so a service on another machine needs a host loopback tunnel and its port here.
- **persist** keeps Saved Sign-ins between Agent Sessions. Propose it when the App Under Test signs in. List the sandbox browser's profile folder (`.config/chromium` for Chromium or `.config/mozilla/firefox` for Firefox) and the app's own config folder. Always list `.local/share/keyrings` alongside them. Never list `.cache`, `.config` or `.local`. Tell the developer these paths hold real sign-ins and that `keek sign-ins forget <project>` removes them.
- **window** sets the Session Window size. Without it, the window fills the Agents Workspace's focus slot above the Session Footer, so the Verification Video size follows the developer's monitor. A smaller window is centred on black at its true size. One app window fills the Session Window with no bar, gap, border or rounding. Use a phone size such as 390x844 for a mobile layout, with the kiosk app variant above.
