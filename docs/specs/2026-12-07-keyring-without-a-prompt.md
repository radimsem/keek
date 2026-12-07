# A keyring without a password prompt

Approved by the developer on 2026-12-07.

## Why

Most Agent Sessions stop at gnome-keyring's "choose a password for the new keyring" prompt. It blocks the Verifier and gets in the developer's way during a Takeover. The sandbox runs its own session bus, which activates `gnome-keyring-daemon` from the host's `/usr/share/dbus-1/services` when an app asks for `org.freedesktop.secrets`. The session `HOME` is an empty tmpfs, so there is no login keyring and the daemon prompts to create one.

## Goals

- No keyring prompt in an Agent Session.
- Apps that store secrets through the Secret Service, Chromium among them, save and read them back within the session.
- A keyring already in the session `HOME` is left as it is, so a later Project State that keeps `~/.local/share/keyrings` between sessions takes over without a change here.

## Non-goals

- Keeping sign-ins between sessions. That is Project State, designed separately.
- Changing the Probe or install sandboxes, which start no session bus.

## Approaches

- Seed a plaintext login keyring before the bus starts (chosen). gnome-keyring reads an unencrypted `login.keyring` with locking off and never prompts. Tested on 2026-12-07: on a private bus with no display, storing and looking up a made-up secret succeeded, and a second bus with the same `HOME` read it back.
- Unlock with an empty password (`printf '' | gnome-keyring-daemon --unlock`). Rejected: tested, storing a secret still asked the prompter to create the collection.
- Hide the secrets service from the bus. Rejected: apps lose the keyring, Electron shows its "keyring unavailable" toast, and some apps can't save credentials at all.

## Design

- `assets/nested/keyring.sh` writes `~/.local/share/keyrings/login.keyring` (a plaintext keyring named `login`, no lock on idle or timeout) and `default` (containing `login`), folder mode 0700 and files 0600, unless `default` already exists.
- `init.sh` runs it before `dbus-run-session`, so it precedes any activation.
- Secrets stay in the tmpfs `HOME`, as they do today with `--password-store=basic`.

## Verification

- Unit: running `keyring.sh` on an empty `HOME` writes both files with those modes; on a `HOME` that has a keyring it changes nothing.
- Live: an Agent Session where Chromium saves a password shows no keyring prompt.
