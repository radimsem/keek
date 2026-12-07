# keek facts

What keek's design was checked against. The design itself is in [`design.md`](design.md).

## First spike results

Run on 2026-10-29 with a nested Hyprland under the developer's own user (no sandbox yet), Cua Driver 0.38 and the plugin loaded only into the nested instance. The agent signed in to a test page in Chromium:

- Click and type landed through the plugin's seat. Cua refuses background input to Chromium, so input needs that seat.
- Chromium exposed no accessibility elements, so the agent clicked by pixel.
- The recording shows Cua's cursor and click markers. Cutting by the Action Log took 20.3 s down to 8.9 s.
- The video ran a steady 1.45 s behind the Action Log.
- Leaks the sandbox now closes: the nested session inherited `DISPLAY=:0` and the developer's D-Bus and accessibility buses. Cua's `action.json` keeps typed passwords in plain text, which the credential scrub handles.

## Sandbox spike results

Run on 2026-10-31 with Hyprland 0.56.2, aquamarine 0.15.1, `cua-hyprland-plugin` 0.33.2-3, Cua Driver 0.38.0, bubblewrap 0.13.1 and pasta 2026_10_02. The scripts and raw output are in [`spikes/sandbox/` at `d594ee0`](https://github.com/radimsem/keek/blob/d594ee0ed5ed3d1198b33fd5f51b9167c4fd62e3/spikes/sandbox/RESULTS.md).

The sandbox works: a Verifier subagent signed in to a test page in Chromium, recorded, with input through the plugin's seat. Inside there is no `DISPLAY` and the buses and namespaces are separate. Through the security-context connection, the screencopy and virtual input globals are hidden. Writes to the developer's config fail, and no sandbox process survives killing its parent.

Not run: `no_focus` against real clicks and keys, and a Takeover through the `keek` submap. Both need a person at the desktop, and #8 and #9 prove them.

Alignment, from 32 clicks across 4 sessions with the window hidden at 15 fps. A click's flip is its time in the video, and the page event is the timestamp the page reads when the click lands:

| Flip in the video, minus | Min (ms) | Median (ms) | Max (ms) | Spread (ms) |
| --- | --- | --- | --- | --- |
| The click call's start at the proxy | 18.9 | 59.3 | 333.0 | 314.1 |
| The click call's end at the proxy | -376.0 | -232.0 | -218.4 | 157.7 |
| The page event | -116.1 | -94.7 | -51.1 | 64.9 |

- A flip can't reach the video before the page acts, so the video's clock sits at least 116.1 ms behind the proxy's zero. keek's constant is 116 ms.
- A click call takes about 250 to 620 ms, and its effect lands at varying points inside it. That accounts for the 314 ms spread. Every flip fell inside its call, so the editor's windows, which keep the whole call plus margins, aren't affected.
- The 64.9 ms spread against the page event is about one frame at 15 fps, and it's what a Takeover cut has to absorb.

A scripted Takeover cut, scanning for magenta frames left from 45 or 46 in each of 3 runs:

| Constant (ms) | Guard (ms) | Magenta frames left |
| --- | --- | --- |
| 100 | 0 | 0, 1, 1 |
| 110 | 0 | 0, 0, 0 |
| 116 | 0 | 0, 0, 0 |
| 116 | 150 | 0, 0, 0 |
| 1536, the offset of Cua's turn clock | 0 | 21, 21, 21 |

At 116 and 150, the first magenta frame was at least 161.9 ms inside the cut and the last at least 185.5 ms inside it. The cut removed about 3.3 s for a 3.0 s Takeover.

What the sandbox needs beyond its plan:

- pasta closes inherited descriptors above stderr, so the process that opens the Wayland connection runs inside pasta: `pasta -- helper connect-exec -- bwrap`.
- pasta's defaults forward ports both ways and map the gateway to host loopback. A host listener on `127.0.0.1` was reachable from inside until `--no-map-gw -t none -u none -T none -U none`.
- `WAYLAND_SOCKET` must be set for Hyprland alone. Set for the whole sandbox, it reaches every bus-activated service. `dbus-run-session` still holds a copy of the descriptor, so a crashed Hyprland's window stays until the session ends.
- Bus-activated services inherit stdout, and a stray line corrupted the MCP stream, so that stream moves to private descriptors.
- `ATSPI_DBUS_IMPLEMENTATION=dbus-daemon` is needed, because the default `dbus-broker` fails without systemd.
- On NVIDIA, Hyprland aborts without `/dev/nvidia*` in the sandbox. `/etc` is mounted read-only, with a resolver file pasta can serve.
- The plugin opens its input socket only with `plugin:cua:enabled` set in the config at load. It refuses typing on any keymap but `evdev/pc105/us`.
- The plugin's `cua-input-v3-2.sock` lives under `$XDG_RUNTIME_DIR/hypr/<signature>/` and has to fit in `sun_path`. With a 25-character runtime folder it can't open, `hyprctl plugin list` still shows the plugin as loaded, and every `foreground` click fails with `production Hyprland input plugin is unavailable`. An 18-character folder fits, so keek always uses `/run/user/<uid>` inside the sandbox. Checked on 2026-11-01 with the versions above.
- Hyprland's Xwayland sets its own `DISPLAY`, never the host's. keek turns it off, which is what makes `DISPLAY` absent.
- `misc.disable_watchdog_warning` keeps Hyprland's warning out of the video.
- A hidden nested window needs a `render_unfocused` window rule to keep rendering, and then records at the host's `misc:render_unfocused_fps` (15 by default), on 0.56.2 and again on [0.57.2](#on-hyprland-0572). A visible window recorded at the monitor's refresh rate in the [session rail spike](#session-rail-spike-results).
- A Session Window's client pid on the host is that of the process that made the connection.
- Every input tool in 0.38.0 takes `delivery_mode`, with `background` as its default (`click`, `double_click`, `right_click`, `type_text`, `press_key`, `hotkey`, `scroll`, `drag`, `set_value`). `foreground` was run for `click` and `type_text`, and the driver requires `get_window_state` before pixel clicks.
- Driver variables, from `health_report` with each one removed: `CUA_DRIVER_RS_ENABLE_WAYLAND`, `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` turn it degraded. Removing `HYPRLAND_INSTANCE_SIGNATURE` or `DBUS_SESSION_BUS_ADDRESS` still reports ok, but `health_report` doesn't test input.
- `xdg-desktop-portal-hyprland` used 95% of a core inside one early session. It wasn't reproduced or explained.

### Network reach results

Probed on 2026-11-03 in a throwaway pasta namespace, not a keek Agent Session, with pasta `2026_10_02.cba3570`, iproute2 7.3.0 and kernel 7.2.8. The namespace used keek's pasta flags, including `--config-net --dns-forward 169.254.1.1 --no-map-gw -t none -u none -T none -U none`.

- pasta's child was uid 0 in a new user namespace and `/usr/bin/ip` worked there. Host addresses and routes were copied, including a connected `192.168.1.0/24`, a gateway host route and a specific `10.200.0.1` route. A `/16` route would lose to the connected `/24` by longest-prefix matching; a `/16`-only block was not tested.
- Before the rules, the router at `192.168.1.1:80` and public `1.1.1.1:443` connected, and DNS at `169.254.1.1:53` returned 61 bytes. Host listeners on its own LAN IPv4 and IPv6 link-local addresses were refused; copied namespace addresses shadowed them.
- With the seven priority-20 unreachable rules and the priority-10 DNS exception, the router, `10.200.0.1:80` and `fe80::1` failed with `ENETUNREACH`. Public `1.1.1.1:443` connected and DNS still replied. Without the exception, DNS failed. A blackhole rule gave `EINVAL`; unreachable gave `ENETUNREACH`.
- Route probes blocked `172.31.255.255`, `100.64.0.1`, `169.254.9.9`, `fd00::1`, `fc12::1`, `fe80::5` and `febf::1`. They routed `172.32.0.1`, `100.128.0.1`, `169.254.1.1`, `fec0::1` and `2001:db8::1`. `127.0.0.1` and `::1` remained local.
- Inside another user namespace (`unshare -U -r`), deleting a rule failed with Operation not permitted and the five IPv4 blocks stayed.

Probed live on 2026-11-03 from inside an Agent Session by `live_project`, which passed, with passt 2026_10_02.cba3570-1:

- `ip route get` failed, and a TCP connect failed with `ENETUNREACH` in under 1 s, for `10.200.0.1`, `172.31.255.255`, `192.168.255.254`, `100.64.0.1`, `169.254.9.9`, `fd00::1` and `fe80::5`.
- `ip route get` succeeded for `172.32.0.1`, `100.128.0.1` and `1.1.1.1`.
- A DNS query to the `resolv.conf` nameserver got a reply.
- `ip -4 rule del to 10.0.0.0/8 pref 20` failed from inside the sandbox.

Not run: a listener on a non-template interface such as a VPN or Docker bridge. This host had no such address and creating one required root. These results do not establish behaviour on other pasta versions.

### Bare nested desktop results

Checked on 2026-11-09 with Hyprland 0.56.2, Omarchy 4.5.0-3, Quickshell 0.3.2 and Chromium 155.0.8059.84, by `live_session_shows_only_the_app`.

- Trial measurement, before the change: a 1440x960 Session Window with the bar and gaps held a window of 1388x882 at 26,52.
- With `bar-off` in the session's `toggles` and gaps, borders and rounding at 0, `list_windows` reported an ordinary Chromium window as 1440x960 at 0,0. Its page reported `innerWidth` x `innerHeight` of 1440x873, so Chromium's tab strip and toolbar take 87 px.
- `--kiosk --app=<url>` reported 1440x960 for the page.
- Omarchy's shell reads `bar-off` when it starts (`/usr/share/omarchy/shell/plugins/bar/Bar.qml`). A frame from the end of the Raw Recording showed no bar and no gap around the window.
- A critical `notify-send` sent 6 s into `start` showed as a card at the top right of that frame. One sent as `start`'s first command showed in no frame of a 6.7 s Raw Recording. The cause wasn't checked.
- The host's `toggles` folder listed the same entries before and after the session.
- With the developer's `decoration.active_opacity` of 0.97, the page's white background showed the wallpaper faintly through the window. With a window rule of `opacity = "1.0 override 1.0 override"` on every class, a 1000x700 crop of the page had one luma value.

### Chromium phone-width pages

Checked on 2026-11-09 with Chromium 155.0.8059.84 on the nested Hyprland:

- A plain `--kiosk <url>` window will not lay out below 500 logical px. A 390x844 Session Window crops a 500 px page. `--force-device-scale-factor` does not help because the minimum is in logical px.
- `--kiosk --app=<url>` opens an app window that takes the Session Window's exact size. The page reported `innerWidth` x `innerHeight` of 1280x800, 390x844 and 360x740 at those Session Window sizes, with no fullscreen exit bubble.

### Host window guard results

Checked on 2026-11-03 with Hyprland 0.56.2 and aquamarine 0.15.1, by `live_a_second_host_window_ends_the_session_as_incomplete`:

- `hyprctl output create wayland` from inside the sandbox opened a second `aquamarine` window on the host, owned by connect-exec's pid.
- The second window never took focus. The host's active window and workspace ended as they began.
- The gap from `openwindow` to `closewindow` for the second window was 32.9 ms, 59.3 ms and 46.7 ms in three runs.
- keek filed the session as an Incomplete Session for a host window, with no Verdict. No sandbox process was left.

### Caught window results

Checked on 2026-11-10 with Hyprland 0.56.2 and aquamarine 0.15.1, by `live_a_developers_nested_hyprland_returns_when_the_last_session_closes`. The test starts a nested Hyprland with a bare config from workspace 1 while one session is open:

- With the session open, the window was floating at 1280x800 on `keek` with `no_focus` true.
- Disabling the host rule alone turned `no_focus` false and left the window floating at 1280x800 on `keek`. The Hyprland wiki (read on 2026-11-10) lists `float`, `size` and `workspace` as static effects, evaluated once when the window opens, and `no_focus` as a dynamic one.
- With keek moving the window to the active workspace and tiling it after the last session closed, it ended tiled on workspace 1 at the size the layout gave it. The host's active window and workspace ended as they began.
- `ps -o comm=` names the Session Window's client process `keek` and the developer's `Hyprland`, which is how keek tells them apart.
- Not covered: whether the tiled window takes focus when the pointer rests where it lands. The host has `input:follow_mouse = 1`.

Seen once on the same day, with an earlier form of the test that sent SIGTERM: the nested Hyprland left its instance folder in `$XDG_RUNTIME_DIR/hypr`, holding `.socket2.sock` and `hyprland.log`. The test gives its nested Hyprland a runtime directory of its own.

### Takeover clipboard results

Read on 2026-11-03 at the aquamarine v0.15.1 and Hyprland v0.56.2 tags, with wl-clipboard 2.3.0 installed. The installed `0.15.1-1` and `0.56.2-4` builds were not compared with those tags.

- Source: aquamarine's Wayland backend binds only `wl_seat` v9, `xdg_wm_base`, `wl_compositor`, `wl_shm` and `zwp_linux_dmabuf_v1` (`src/backend/Wayland.cpp:119-137`), and takes only a keyboard and a pointer from the seat (`:348-366`). It never calls `get_data_device` and binds no primary selection or data-control manager, so a nested Hyprland has no path to the host selection, during a Takeover or outside one.
- Source: Hyprland 0.56.2 offers a security-context client `wl_data_device_manager` and primary selection (`src/managers/ProtocolManager.cpp:362`, `:387`), but not `zwlr_data_control_manager_v1` or `ext_data_control_manager_v1` (`:202`, `:218`).
- Source: the sandbox runs with `--clearenv`, a tmpfs over `XDG_RUNTIME_DIR` and its own network namespace, so the host's Wayland and D-Bus sockets are absent. `wl-paste` and `wl-copy` inside it see the nested clipboard only, and Cua Driver's `clipboard_read` and `clipboard_write` act on the nested clipboard too.
- Not covered: code loaded into the nested Hyprland as a plugin runs in the process that holds the host connection, and could bind `wl_data_device_manager` while the Session Window has focus. ADR 0006 places hostile code out of scope.
- Live: `live_a_takeover_keeps_the_host_clipboard_apart_from_the_nested_one` ran three times on 2026-11-03 and printed `Clipboard check not run: clipboard formats cannot be restored faithfully.` each time. The host clipboard held a copy from a Chromium-based app, which offers `chromium/x-source-url` and `chromium/x-internal-source-rfh-token` beside its text, and `wl-copy` can't put those back. The test left the clipboard, focus and workspace untouched.

Not run: the live Takeover clipboard check itself. It runs when the host clipboard holds only text or a single type.

So the host clipboard reaches a session only when keek carries it in. Since #86 keek does that during a Takeover, host to session only. Read on 2026-11-23 with wl-clipboard 2.3.0-1 and Omarchy 4.5.0-3 installed:

- Channel: pasta closes descriptors above stderr and the sandbox's stdin and stdout carry Cua Driver's MCP stream, so no descriptor reaches the sandbox from the daemon. The session folder is bind-mounted at the same path inside, so a FIFO there, created 0600 by keek before the sandbox starts, is the channel. The reader inside opens it read-write, so a reader stays present between frames and the daemon's non-blocking open fails at once with `ENXIO` when the reader is gone.
- Source: Omarchy's shell keeps a clipboard history (`$OMARCHY_PATH/shell/plugins/clipboard/`). It watches `wl-paste --type text --watch capture.sh` and writes `$HOME/.local/state/omarchy/clipboard-history.json`, which inside the sandbox is on the throwaway HOME tmpfs. `capture.sh` exits without recording when `CLIPBOARD_STATE` is `sensitive` or the offer lists `x-kde-passwordManagerHint`.
- Docs: `man wl-copy` (2.3.0) says `--sensitive` hints that the data holds passwords, keys or other sensitive content, and `wl-paste --watch` sets `CLIPBOARD_STATE=sensitive` when it sees `x-kde-passwordManagerHint` among the types. keek copies with `--sensitive`, so the carried text stays out of the nested history. A `--clear` gives the watcher empty input, which `capture.sh` drops.
- Binary: `strings /usr/bin/wl-copy` lists `mkdtemp`, `TMPDIR` and `/tmp`, so `wl-copy` most likely keeps what it serves in a temporary file. Inside the sandbox `/tmp` is a tmpfs of its own, and the clear on Done makes that `wl-copy` lose the selection. Not checked: that it removes the file when it exits.

- Ordering: the daemon writes the clear frame before it releases the held call, but nothing acknowledges that `wl-copy --clear` has run. A held call that is itself `clipboard_read` could start within those few milliseconds. A failed clear is logged and the call is released anyway.

Not checked on a live nested desktop: that a carried text pastes with the nested paste shortcut, that it is absent from the nested clipboard history panel after Done, that `clipboard_read` returns nothing of it after Done, that `grep -r` finds it in no Evidence text file, and that the host clipboard ends as it began. These need a person at the desktop with a made-up secret. `live_a_takeover_carries_host_text_in_and_nothing_out`, the earlier live clipboard test rewritten for this rule, checks the carry, the clear and the host clipboard when the host holds only text; it has not run.

### Live test cleanup results

Checked on 2026-11-03 with Hyprland 0.56.2, over every live test file:

- Each live test's daemon exited on SIGTERM within the 5 s grace: 12 daemons, none of which needed SIGKILL.
- After each file, no keek daemon was left and the host had no `keek-footer` layer, so no Session Footer stayed on the Agents Workspace.
- The host's focus, workspace and window count ended as they began.

### Notification results

Checked on 2026-11-09 in the Omarchy shell's notification plugin (`/usr/share/omarchy/shell/plugins/notifications`).

- A low urgency notification shows for 5 s and a normal one for 8 s, stretched to at most 30 s when the sender asks. A critical one stays until it is clicked or closed. In the first trial a normal "Agent needs you" notification expired after 7.4 s while the Help Request waited 3:12.
- `org.freedesktop.Notifications.CloseNotification` returns success but leaves a card on screen, because the shell keeps a visible card after its sender closes it. `omarchy-notification-dismiss <summary>` takes off every card whose summary contains that text.
- Do not disturb doesn't silence `omarchy-notification-send`, whose app name is `omarchy-action`.

### Opening Evidence results

Checked on 2026-11-08 with Hyprland 0.56.2, GTK 4.24.1, gtk4-layer-shell 1.3.0 and xdg-desktop-portal 1.22.1, from a gjs script outside keek. The daemon had exited with no log line and no core dump when Open video was pressed during the first trial.

- `gtk::FileLauncher::launch` with a gtk4-layer-shell window as parent gets `Error 71 (Protocol error) dispatching to Wayland display`, and GDK exits the process with status 1. A Session Footer is such a window, so the button ended the daemon and every open session.
- With no parent, or from an ordinary toplevel, the process survives, but the launch through the portal neither completed nor failed within 15 s, and no player opened.
- `gio::AppInfo::launch_default_for_uri` opened mpv, the default for `video/mp4`, at once.

### Still-screen results

Measured on 2026-11-08 with ffmpeg's `freezedetect` (`d=0.5`) on two Raw Recordings of the deployed login page at 1440x960, from the first trial.

- During a 4:43 Help Request wait, the code field's blinking caret, Cua's agent cursor and the login page's animated chart changed about 100 pixels every 1 to 3 seconds. At -60 dB that split the wait into 102 frozen pieces, so the editor showed it at real speed. At -55, -50, -45 and -40 dB it was one frozen span.
- At -55 dB the session with a wrong password still showed change while the Verifier typed and for 0.6 s as the error message appeared after the sign-in click.
- Only one machine and one app were measured.

### Takeover blur results

Checked on 2026-11-09 with ffmpeg's `gblur` on a 1440x960 Raw Recording from the first trial. The frame showed the authenticator step after the developer had typed all six digits of the code into its boxes.

- At `sigma=40` (height / 24, the editor's rule) no text on the page is readable, the six digits included. Only the page layout, the chart line and the button shapes remain.
- At `sigma=20` the six code boxes show only grey blobs.
- Only one app and one frame size were checked. Text larger than these 20 px digits needs a new check.

### Recording idle results

Checked on 2026-11-09 with Cua Driver 0.38.0 and `trycua/cua` at `b5adb8a35`, from the second trial, where a Verification Video ended 7.5 minutes before its session.

- Cua Driver stops its recording once 300 s pass without a tool call (`CUA_DRIVER_RS_RECORDING_IDLE_TTL_SECS`, `cua-driver-sdk/src/runtime.rs`). A thread checks every 30 s, so the cut lands 300 to 330 s after the last call. Any tool call resets it, `get_recording_state` included.
- The cut finalises a playable `recording.mp4`, and a later `stop_recording` still reports success, so nothing tells keek the recording ended early.
- A live session holding a Help Request with no Takeover recorded 329.8 s of 428.8 s. With Cua's TTL set to 5 s, a 60 s Help Request recorded 29.7 s of 68.6 s without a keepalive and 70.4 s of 69.0 s with a keepalive each second.

### Screen comparison results

Written on 2026-11-23 for the Takeover hand-back. The limit comes from the Still-screen results above. It was not measured on live `get_desktop_state` frames.

- keek takes one `get_desktop_state` screenshot once Take control completes, and another at Done. It decodes both with gdk-pixbuf (PNG or JPEG) and compares them pixel by pixel. gdk-pixbuf 2.44.8 on the development machine loaded PNG through glycin, and the fake-screenshot tests decode real PNGs through it.
- A pixel differs when any RGB channel differs by more than 16, which absorbs JPEG noise. Screens of different size count as changed.
- The screen looks unchanged when at most 0.02 % of its pixels differ: 276 pixels on a 1440x960 screen, 4 on the 200x100 test screens. The measured caret, agent cursor and animated chart changed about 100 pixels at a time.
- A baseline or a fresh screenshot that cannot be read counts as changed, so the Verifier gets today's note.
- The baseline is taken after Take control completes, so a developer who changes the screen before it is captured makes the comparison miss that change. A typed character that changes fewer than 276 pixels also reads as unchanged. Both cost the Verifier one re-read of the screen.

Not run: a live Takeover with a real Help Request, so the limit is untested against real frames.

### Third trial results

Checked on 2026-11-09 with Cua Driver 0.38.0, Hyprland 0.56.2 and Chromium 155.0.8059.84, from the third trial.

- `drag` with `delivery_mode` set to `foreground` drew a precise rectangle on a pdf.js canvas on the first try, at 305 % zoom on an unrotated page and at 244 % on a view rotated 90 degrees.
- Chromium's GTK file dialog (xdg-desktop-portal-gtk) accepted Ctrl+L, a typed absolute sandbox path and Enter. A .pdf filter did not block a typed .txt path.
- `${NAME}` substitution ran in four sessions, and a grep of all Evidence and logs for the value found nothing.
- `type_text` into a password field returns `effect: unverifiable`, and the field can't be read back.
- `get_window_state` on the portal's file dialog failed once with `surface_identity_unproven` and worked in another session. Seen once, not reproduced.

## Session rail spike results

Run on 2026-11-22 for #88 with Hyprland 0.56.2 (`efb5099`), aquamarine 0.15.1, wf-recorder 0.6.0, mpv and Chromium, on one monitor of 3440x1440 at 180 Hz and scale 1. The scripts and raw output are kept at commit [`be4fbc1`](https://github.com/radimsem/keek/tree/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail) and are not in the tree. The videos were not kept.

How it was run: a nested Hyprland with a bare config under the developer's uid, not a keek Agent Session (no sandbox, no Cua Driver). The host rule is keek's (`float`, 1280x800, `no_initial_focus`, `no_focus`, `render_unfocused`, a workspace with `silent`). The client is mpv's `testsrc2` or a Chromium canvas that draws on every animation frame. The recorder is `wf-recorder --no-damage -c libx264 -x yuv420p`, the flags Cua Driver 0.38.0 passes (read from the binary's strings). After every move the script checked that the developer's focused window and active workspace were as before, that `no_focus` was still true and that the nested output was still 1280x800.

### Placements tried

Each was recorded for 8 s with mpv ([`matrix-1.log`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/matrix-1.log)):

| Placement of the host window | Raw Recording | Result |
| --- | --- | --- |
| A named workspace nobody views (`name:keek-spike`) | 1280x800, 15.14 fps, longest gap 66.8 ms | Works |
| A special workspace left closed | 1280x800, 15.14 fps, longest gap 67.6 ms | Works |
| In view on the active workspace | 1280x800, 180.08 fps, longest gap 7.4 ms | The monitor's refresh rate |
| On the active workspace, fully right of the monitor | wf-recorder wrote no file | Fails: no frames |
| On the active workspace, fully below the monitor | wf-recorder wrote no file | Fails: no frames |
| On the active workspace, fully left of the monitor | 1 frame | Fails |
| In view with `opacity` 0 | 1280x800, 169.74 fps, one 518.8 ms stall | Rejected: records at the monitor's rate, sits over the developer's screen, stalled |

A window outside the monitor's bounds isn't rendered, so `render_unfocused` doesn't keep it going. `hyprctl setprop` answers `unknown request` on 0.56.2, so props go through `hl.dsp.window.set_prop` in `hyprctl eval`, and the opacity prop is named `opacity`.

The placement that works is a workspace nobody views, with the window rule keek already has. The rail's Session Windows would sit on one such workspace (a name of its own, or a special workspace) and the focus slot's on `keek`. Both keep 1280x800 and 15 fps while hidden, which is `render_unfocused_fps`, and `no_focus` stayed true throughout. A window shown records at the monitor's refresh rate (180 fps here, as variable frame rate), so a Raw Recording changes its rate when a window is swapped in, as it already does when the developer opens `keek`.

Not run:

- A headless output as an unseen screen. Omarchy's `monitor-workspaces.lua` renumbers and moves workspaces on `monitor.added` and `monitor.removed`, and its own comment says moving workspaces during a removal can crash Hyprland. That is a risk to the developer's session.
- Showing the window on `keek` on the real monitor. Switching the developer's workspace would hide the window they are working in, so "shown" was the active workspace (2), with the window floated at 2000,40 for a few seconds at a time.
- Stacking a window under another window on a visible `keek`, for the same reason.

### Swapping ten times

`swap-test.sh` moves the window between the active workspace (1.2 s) and the hidden one (1.8 s) ten times while recording. A move took 4 to 26 ms (`hl.dsp.window.move` with `follow = false`). Focus, workspace, `no_focus` and the nested output's size were checked after each move and never changed in a completed run. Eight runs swapped:

| Run | Client | Load average before | Result |
| --- | --- | --- | --- |
| [`mpv-a`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-a.log), [`r1`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-r1.log), [`r2`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-r2.log), [`swap1`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-swap1.log) | mpv | not logged, not logged, not logged, 18.8 | Continuous: 1280x800, ten shown spans of 1.4 s, longest gap 66.3 to 71.0 ms, no frozen span of 0.2 s |
| [`chromium-b`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-chromium-b.log) | Chromium | 1.9 | Continuous: longest gap 66.3 ms, no frozen span |
| [first run](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws.log) | mpv | not logged | Three gaps of 539 to 893 ms and three frozen spans, each at a swap to shown |
| [`r3`](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-r3.log) | mpv | not logged (9.3 read just after) | Eight gaps of 249 ms to 2.7 s, in both shown and hidden spans |
| [first Chromium run](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-chromium.log) | Chromium | not logged | No gap, three frozen spans of 0.7 to 2.1 s |

In the five continuous runs the Raw Recording kept its size and its length matched the wall clock, with 15 fps while hidden and 180 fps while shown. The three stalled runs were all on a desktop where other builds were running, but a run at load 18.8 was clean, so load is a suspect and not a proven cause. A control that never showed the window, `control1`, also stalled badly enough to trigger the dialog below, so the stalls aren't caused by the swap. `control2` ([log](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/swap-hidden_ws-mpv-control2.log)), the same schedule with no show, was clean at 15.15 fps.

A hazard found on the way: Hyprland's "Application Not Responding" dialog. With `misc:enable_anr_dialog` true and `misc:anr_missed_pings` 3 (this host), two runs under load made the host open a `hyprland-dialog` for the nested window ("An application aquamarine - WAYLAND-1 - aquamarine is not responding"). It took focus on the developer's workspace, `no_focus` on the window notwithstanding. The first appeared during `control1` and ended that run. The second stayed open after its window was gone, and focus came back to the developer's window when its process was terminated. The dialog offers Terminate and Wait, and its Terminate would end the session's desktop. It did not appear in the real Agent Session below, and keek does not handle it.

### Stills

Both paths bypass Cua Driver and keek's MCP proxy: `grim` is a separate Wayland client, so it can't write an Action Log turn, and keek's Session Timeline is built from the calls its proxy forwards. Both returned the current frame, with the clock drawn on the test pattern matching the recording's time. A still was a 640x400 JPEG (`-s 0.5 -q 70`), 24 to 27 KB. `time` measured the process, with 10 stills 3 s apart over 30 s after 15 s without any, hidden, load average about 1:

| Path | Wall per still | CPU per still | Raw Recording during the stills |
| --- | --- | --- | --- |
| `grim -T <stableId>` on the host (ext-image-copy-capture of the toplevel; the id is `stableId` from `hyprctl clients -j`) | 48 to 52 ms | about 45 ms | 15.36 fps over 47.1 s, longest gap 67.4 ms, 15 to 16 frames in every second, with and without stills ([log](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/still-toplevel-2.log)) |
| `grim` on the nested Hyprland's own socket (wlr-screencopy of its output) | 83 to 101 ms | about 39 ms | 15.14 fps over 47.6 s, longest gap 69.8 ms, 15 to 16 frames in every second ([log](https://github.com/radimsem/keek/blob/be4fbc1804da3640056f8306e6d814628f462981/scripts/spike-rail/output/still-nested-2.log)) |

The host path captures a window on a hidden workspace without showing it and needs nothing from the sandbox, so it is the path to build on. Its colours came out about 10% darker (mean luma 114 against 127 for the nested path). The cause wasn't checked. The nested path needs the nested socket, which lives on the sandbox's private `/run/user/<uid>`; how to reach it was not checked.

### In a real Agent Session

Run on 2026-11-23 with Hyprland 0.56.2 and the pinned Cua Driver, in a real keek Agent Session with a 1690x1298 Session Window, while nobody touched the desktop. [`tests/live_rail_spike.rs`](../tests/live_rail_spike.rs) opens the session, hides and shows its window ten times, takes stills with `grim -T` while the Verifier clicks, and checks `actions/` and `timeline.json` against the click count. Its first runs failed its own focus check whenever the developer switched windows, so it now requires only that the workspace stays put and that the Session Window never takes focus.

- **Out of sight.** The Session Window sat on a workspace nobody viewed, with keek's `render_unfocused` rule. `hl.dsp.window.move` with `follow = false` moved it in 3 to 10 ms. `no_focus` held throughout and the window never took focus.
- **Swaps.** Ten swaps between shown and hidden left the Raw Recording continuous: 4862 frames over 94.4 s at 1690x1298, largest gap between frames 73 ms overall and 68 ms during the swaps, no gap over 120 ms and no frozen span.
- **Stills.** `grim -T <stableId>` on the host captured the hidden window. Nine stills took 88 to 120 ms of wall time and about 90 ms of CPU each, about 17 KB per half-scale JPEG.
- **Verifier latency.** A Verifier click took 279 to 309 ms alone and 261 to 307 ms while a still was taken.
- **Evidence.** `actions/` and the Session Timeline held exactly the 13 Verifier clicks, so stills enter neither.
- **Not to use.** A window outside the monitor's bounds records nothing, and opacity 0 stalled (see Placements tried).
- **Application Not Responding.** The dialog seen under load in the harness runs above did not appear in the real session. keek has no handling for it.

keek's session rail builds on this: a rail session's Session Window waits on the `keek-rail` workspace and its card shows a `grim -T` still taken every 3 s.

### On Hyprland 0.57.2

Checked on 2026-11-29 with Hyprland 0.57.2 (`11cbc6c`), aquamarine 0.16.0, Chromium 158 and the pinned Cua Driver, after the host moved from 0.56.2 on 2026-11-27. `misc:render_unfocused_fps` was 15.

What the source says, comparing the `v0.56.2` and `v0.57.2` tags:

- The render-unfocused timer (`Renderer.cpp`) is unchanged: every `1000 / render_unfocused_fps` ms it releases one queued commit and sends frame callbacks to each `render_unfocused` window that `shouldRenderWindow` says isn't drawn. `shouldRenderWindow` is unchanged too.
- 0.57 adds `render:not_shown_fifo_lock`, default `always` (0). A commit with a FIFO barrier from a surface nobody sees is now held until presented, `render_unfocused` windows included unless the option is `ignore_unfocused`. For a hidden window the timer above is what releases it. 0.56 dropped the lock once the barrier cleared.

Measured, each Raw Recording through `wf-recorder --no-damage -c libx264 -x yuv420p`:

| Setup | Result |
| --- | --- |
| A bare nested Hyprland with mpv `testsrc2`, on `keek`, on `keek-rail` as keek places it, and on `keek-rail` after the focus spot | 15.00 to 15.02 fps for each, longest gap 72 ms |
| The same on `keek-rail`, moved there at map time at 1690x1298 and 1691x1298, with a `grim -T` still every 2.5 s | 15.00 to 15.38 fps |
| Three nested windows at once, one on `keek` and two on `keek-rail`, with mpv, a Chromium canvas, or nothing drawing | 14.75 to 15.14 fps for each |
| The host rule disabled and created again while recording, as a second daemon's first open does | 15.09 fps for both windows |
| Two real Agent Sessions on keek's own build, one in focus and one on the rail ([`live_rail_recording.rs`](../tests/live_rail_recording.rs) in its first form) | focus 469 frames over 32.8 s (14.25 fps), rail 314 frames over 21.4 s (14.59 fps) |
| Four real Agent Sessions opened at once, one in focus and three on the rail (`live_sessions_opened_together_record_in_focus_and_on_the_rail`) | 11.64 to 12.73 fps for each |

So on 0.57.2 a rail window keeps recording at about `render_unfocused_fps`, as on 0.56.2.

The developer's own daemon agrees, on build `48082c2` from 2026-11-29T11:31Z: `invoices_12-57-17` stayed on the rail for its whole run and recorded 10,110 frames over 658.4 s (15.4 fps), and `invoices_12-28-05`, in focus, recorded 322 frames over 21.2 s (15.2 fps).

Not explained: on 2026-11-29 from 08:08 to 08:12 UTC, an installed 0.2.0 daemon, built 2026-11-27T13:47Z, ran six `invoices` sessions with live Verifiers, up to four at once, which two clients opened within seconds of each other. The session in focus recorded 677 frames over 45.3 s. Every rail session got one frame per rail still instead, 3 to 4 s apart: 25 frames over 72.0 s, 9 over 29.0 s, 7 over 21.0 s and 5 over 12.3 s. The setups above didn't reproduce it, and two `invoices` sessions at once on the same daemon at 09:05 UTC recorded 15.3 and 15.4 fps. `render:not_shown_fifo_lock` was left at its default, and setting it to `ignore_unfocused` wasn't tried.

### Not run

- Whether `/proc/<pid>/root` reaches the nested socket from the host.
- Stills of a window shown on `keek`.

## Facts this design rests on

Checked on 2026-10-31 in Cua Driver 0.38.0 and `trycua/cua` main `a9902d2`:

- `cua-driver mcp` is a stdio MCP server that owns its runtime on Linux and shuts down on stdin EOF. Without a `session` argument, `start_recording` records every call on that connection.
- `CUA_DRIVER_RS_TELEMETRY_ENABLED=false` turns telemetry off. It is on by default.
- A tool's `read_only` flag is published as `annotations.readOnlyHint`. Cua records a turn for a tool that isn't read-only, except lifecycle and recording tools, `run_steps` and `run_script` (`tool.rs:2270`). Each step inside `run_steps` records its own turn.
- `recording_args_for` (`tool.rs:6367`) redacts `clipboard_write` text and `browser_dialog` prompts, but not `type_text`, `browser_type` or `set_value`.
- `end_session` runs the session's recording cleanup, so a Verifier calling it would end the recording.
- bubblewrap 0.13.1 has `--overlay-src`, `--overlay` and `--tmp-overlay`.

Checked on 2026-10-30:

- Cua Driver is a Rust MCP server and CLI under the MIT license, latest release 0.38.0 (pre-release). Its Hyprland support is listed as experimental. Its recorder takes one monotonic anchor for the video and cursor track, but reads turn times from a clock that starts after the video backend's 1.5 s startup probe ([#6210](https://github.com/trycua/cua/issues/6210)).
- `cua-hyprland-plugin` 0.33.2-3 is packaged by Omarchy and depends on exactly `hyprland=0.56.2-4` and `aquamarine=0.15.1-1`.
- A nested Hyprland's window always has class `aquamarine` and title `aquamarine - WAYLAND-1`; neither can be set (aquamarine v0.15.1 `src/backend/Wayland.cpp:558-559`).
- Its output follows every resize of that window and can't be pinned (`Wayland.cpp:541-556`, Hyprland v0.56.2 `src/output/Monitor.cpp:215-243`). A floating window of fixed size gives an output of exactly that size.
- Hyprland 0.56.2 implements `wp_security_context_v1`. Clients on such a socket see a whitelist of globals without screencopy, virtual keyboard or virtual pointer (`src/protocols/SecurityContext.cpp`, `src/managers/ProtocolManager.cpp:348-395`). A nested Hyprland binds only whitelisted globals.
- libwayland honours `WAYLAND_SOCKET`, and aquamarine connects with `wl_display_connect(nullptr)` (`Wayland.cpp:100`).
- `git worktree remove` deletes git-ignored files with the worktree, which is why Evidence lives outside the repository.
- bubblewrap 0.13.1 and pasta are installed on the reference machine.
- Cua Driver records native Wayland video with wf-recorder. Its docs list Hyprland as experimental, with input tested only for LibreOffice Calc and Inkscape; Chromium raw input is "not covered".
- Cua Cloud and Fleets ended on 18 October 2026. Cua Spaces runs containers, VMs and microVMs; its Linux app supports Ubuntu 24.04 only. Cua's Omarchy image is a stock Omarchy edge VM for amd64.
- `trycua/e2e-test-agent` (Apache-2.0) plans a PR journey, drives the app and writes a verdict, report and recording, in GitHub CI against a Cua desktop pool on X11.
- Cua's cursor is a plain arrow in the session's colour that floats while resting. Action marks, click ripple, glow, squish and rotation are settings that default to off.
- Claude Code passes an MCP server no caller identity. It aborts a local MCP call after 30 minutes with no response or progress (`CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`).

Checked on 2026-11-03 against the Hyprland wiki:

- A Hyprland 0.56.2 window rule matches class, title, tag, workspace and window state, never a pid. A dispatcher selector takes `pid:...`.

Checked on 2026-11-03 with bubblewrap 0.13.1 and pasta 2026_10_02.cba3570:

- bwrap's `--args FD` accepts `--setenv`. It reads NUL-separated arguments from `FD` and parses them where the option stands, so an earlier `--clearenv` still wins and a later `--setenv` still overrides. Values keep spaces, tabs, quotes and `=`, and an empty file adds no arguments. bwrap reads from the descriptor's current offset and reports no error when that offset is already at the end, so a writer must rewind first. bwrap closes `FD` after reading, refuses a nested `--args`, and counts the expanded arguments toward its 9000 limit (`parse_args_recurse`, `bubblewrap.c`).
- pasta passes its own environment to the command it starts, so a value can reach that command without appearing in any argument list.
- bwrap's `--disable-userns` can't be used with a Chromium App Under Test. It sets `user.max_user_namespaces=1` and enters a nested user namespace, so a nested `bwrap` or `unshare -U` inside fails with ENOSPC, which also takes away Chromium's own sandbox; its SUID fallback then aborts, because `chrome-sandbox` is not root-owned in a sandbox mapping only one uid. `list_windows` never finds the window. Chromium runs if it is started with `--no-sandbox`, which keek can't ask of a Project's Setup Script. Checked on 2026-11-03 with bubblewrap 0.13.1 and Chromium from Omarchy.

## Project Layer spike results

Checked on 2026-11-01 with bubblewrap 0.13.1, pasta 2026_10_02, Hyprland 0.56.2 and btrfs. The following checks ran on that host:

- bubblewrap's first `--overlay-src` is the bottom layer. Sessions use Project Layer, then worktree tree, then `--tmp-overlay`. Reversing the lower layers exposed stale install output over changed source. Files from the tree must win.
- Install uses `--overlay-src <tree> --overlay <upper> <work> <worktree>`. Upper-directory whiteouts and opaque directories survive renaming and work as lower layers with another tree. Overlay work directories can contain mode-000 `work/work`, so cleanup changes directory permissions first.
- pasta and bubblewrap pass the child's exit status through. pasta `-T` forwards namespace connections to the named host ports: the forwarded listener connected and another host listener was refused. `-T none` forwards none.
- The host Session Window belongs to connect-exec, pasta's child, rather than pasta itself. `/proc/<pasta pid>/task/<pasta pid>/children` lists that child on this kernel; other task children can be checked as well.
- Hyprland window resizing uses `hl.dispatch(hl.dsp.window.resize({ window = 'pid:N', x = W, y = H, relative = false }))`, after the client maps and before recording.

A real session on 2026-11-01 ran `python3 -m venv` and `pip install` in `install`: DNS and TLS worked, a first open took 5.5 to 7.0 s and a reuse 2.6 s, and a 640x480 setting produced a 640x480 Raw Recording. A venv's console scripts have an absolute shebang, which is why the worktree has a fixed path inside the sandbox.

## Toolchain Store results

Checked on 2026-11-04 with `/usr/bin/mise` 2026.10.25 linux-x64 (2026-10-31), against mise's documentation for v2026.10.21, in a scratch folder with `env -i`. Only jq was installed; node, rust, python, pnpm and yarn were not installed by this check.

- `MISE_DATA_DIR`, `MISE_CONFIG_DIR`, `MISE_CACHE_DIR`, `MISE_STATE_DIR`, `MISE_SYSTEM_CONFIG_DIR` and `MISE_GLOBAL_CONFIG_FILE` move each of mise's folders. mise also writes under `$HOME/.local/share/mise`, so keek sets `HOME` inside the store too.
- With only the folders above moved, mise still read `/etc/mise/conf.d/omarchy.toml`, and `mise install` failed on a tool that file names. Pointing `MISE_SYSTEM_CONFIG_DIR` at an empty folder fixed it.
- Before any install, `mise where node@24` resolves the pin against the newest remote release (24.22.2) and fails with "not installed". After an install, `mise where jq@1` reports the newest installed match, `.../installs/jq/1.7`, whose folder name is the version.
- `mise install jq@1.7` when it is present prints "already installed" and downloads nothing. `mise bin-paths jq@1.7` works for an installed tool that no config activates.
- mise's rust backend uses `RUSTUP_HOME` and `CARGO_HOME`; the settings `rust.rustup_home` and `rust.cargo_home`, or `MISE_RUSTUP_HOME` and `MISE_CARGO_HOME`, take precedence, and with explicit homes mise runs its own rustup-init. Toolchains live in `RUSTUP_HOME`. A rust pin inside the sandbox has not run.
- The registry maps node to `core:node`, python to `core:python`, rust to `core:rust`, pnpm to `aqua:pnpm/pnpm` and yarn to `vfox:jdx/vfox-yarn`.
- On this host `/usr/bin/node` is v26.12.0, and there is no `/usr/bin/cargo`, `pnpm` or `yarn`. The developer's `~/.config/mise/config.toml` and `~/.local/share/mise/installs` exist and were left unchanged.

## Cua Driver refusal texts

Checked on 2026-11-09 with Cua Driver 0.38.0, from the third trial. Each arrives as text content with `isError` true.

- `click` without a pid: `Missing required integer field: pid`
- `get_window_state` for a pid that owns no window: `No windows found for pid 158. Provide window_id.`
- `click` with an unknown capture: `capture-bound click refused: capture id is unknown`

The three texts were seen in the third trial. `live_click_with_only_window_id_lists_the_windows` measured the first on 2026-11-09, and that `list_windows` called with `{}` returns its list as one text item in this shape:

```
Found 1 windows:
  window_id=94036789428144 pid=158 "keek fixture - Chromium" 1691x1298+0+0 app=chromium
```

That `list_windows` is read-only, so Cua records no turn for it, is read from source. A Cua Driver version change rechecks these texts.

## Element tokens in input tools

Checked on 2026-11-26 in the Cua Driver 0.38.0 source, read only, for Delegated Steps:

- The Linux `click`, `double_click`, `right_click`, `type_text` and `set_value` tools each take `element_token` with `pid` (`platform-linux/src/tools/impl_.rs`). The token carries the window, so `window_id` can be left out.
- `set_value` reads `pid` as required, although its schema calls it optional with a token. It refuses a call without a token.
- `type_text` with a token resolves that element and types into it, so a Delegated Step needs no click first. The portable `TypeTextInput` in `cua-driver-contract` has no `element_token`; it is used only for the desktop-scope path without a pid.
- On a combo box or list with no editable value, `set_value` picks the option whose name is `value` through AT-SPI `Selection` (`atspi/mod.rs`, `set_value_token`).
- The contract's `ClickInput` takes `element_token` as one of three exclusive positions, with coordinates or a capture.

None of this was run against a live desktop.

## Omarchy startup cover

Checked on 2026-11-14 against Omarchy 4.5.0-3 source:

- `/usr/share/omarchy/shell/services/BackgroundIntro.qml` maps a full-screen black startup cover with namespace `omarchy-background` at the overlay level (3).
- It skips the startup cover when the trimmed text of `~/.local/state/omarchy/background-intro.session-id` equals `OMARCHY_SESSION_ID` (falling back to `HYPRLAND_INSTANCE_SIGNATURE` when the variable is empty). `omarchy-theme-bg-boot-intro` also exits early for a matching marker.
- A 10 second fallback timer releases the startup cover when the background or shell does not become ready. An install eval saw the cover hide the app for 6 to 14 seconds.

Checked the same day in a nested Agent Session, by `live_the_first_recorded_frame_shows_the_app_instead_of_a_black_cover` on a white fixture page:

- With a marker that didn't match and no wait, the first frame of the Raw Recording had a mean luma of 14, which is video black.
- With a matching marker bound read-only and `OMARCHY_SESSION_ID` set, the test passed and `open_session` took no longer.
- With a marker that didn't match, waiting until no overlay-level `omarchy-background` layer was left also passed, and the test took about 5 s longer.

## Saved Sign-ins

Checked on 2026-12-07 on the developer's machine while planning, with chromium 158.0.8127.107, firefox 161.0.1 and libsecret 0.21.8.2 (versions from `pacman -Q`). Chrome, Brave and Edge are not installed there.

- Chromium 158 `Cookies`: `meta` holds version 24 and last compatible version 24. Times are microseconds since 1601-01-01, an offset of 11 644 473 600 s from the Unix epoch. `samesite` is -1 for unspecified, 0 for none, 1 for lax and 2 for strict.
- Chromium values start with `v10`, encrypted with the key derived from "peanuts", or `v11`, encrypted with the key derived from the password in the host keyring. The key is PBKDF2-HMAC-SHA1 with salt `saltysalt`, 1 iteration and 16 bytes, and the cipher is AES-128-CBC with an IV of 16 spaces and PKCS#7 padding. From version 24 the plaintext starts with the SHA-256 of `host_key`.
- `chromium::SCHEMA_V24` matches, statement for statement, the `.schema` of the store Chromium 158 wrote on this machine (compared on 2026-12-07 without reading any row).
- Chromium 158 on Linux keeps the store in `<profile>/Cookies` (`~/.config/chromium/Default/Cookies` here). Chromium on Windows moved it to `<profile>/Network/Cookies`; keek reads either, preferring `Network/`.
- The host keyring holds the Chromium password under `xdg:schema` `chrome_libsecret_os_crypt_password_v2` and `application` `chromium`, labelled "Chromium Safe Storage". The `application` values and labels for Chrome, Brave and Edge are unchecked.
- Firefox 161 `cookies.sqlite`: `user_version` is 17, and `firefox::SCHEMA_V17` matches the `.schema` of the store Firefox 161 wrote on this machine (compared on 2026-12-07 without reading any row). `expiry` is milliseconds since the Unix epoch, and `lastAccessed`, `creationTime` and `updateTime` are microseconds. `sameSite` is 0 for none, 1 for lax, 2 for strict and 256 for unset. `schemeMap` is 1 for HTTP and 2 for HTTPS.
- Firefox before 142 stored `expiry` in seconds (Mozilla bug 1972757). keek doesn't know which `user_version` came with the change, so it reads only stores at version 17 or later and asks for a Firefox update below that.
- A running Firefox keeps recent cookies only in `cookies.sqlite-wal` until it checkpoints, so a copy without the `-wal` file misses a fresh sign-in.
- In an empty `HOME`, Firefox 161 makes its profiles in `.config/mozilla/firefox`, with a `profiles.ini` that has an `Install4F96D1932A9F858E` section. A running Firefox holds a POSIX write lock on `<profile>/.parentlock`.
- Firefox 161 names an install's section `[<hash>]` in `installs.ini` and `[Install<hash>]` in `profiles.ini`, with the same 16-character hash (headers checked on this machine on 2026-12-07).
