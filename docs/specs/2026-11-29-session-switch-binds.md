# Session switch binds: Super+Ctrl+Alt+1 to 4

Approved by the developer on 2026-11-29. Lands before the 0.3.0 tag.

## Why

The developer's keyboard uses F1 and F2 to switch its Bluetooth host between computers, so keek's documented Super+F1 to Super+F4 binds move the keyboard to another machine instead of switching sessions. The replacement must be free in Omarchy, in Hyprland and in the developer's own binds.

## Goals

- Keyboard switching between the Agents Workspace's sessions 1 to 4, without the function row.
- A chord no current Omarchy bind uses, so nothing is overridden on any workspace.
- Every place that names or detects the bind moves together: keek's docs, keek's rail card, and the omarchy-keek Bar Widget.

## Non-goals

- Cycling (previous or next session).
- Supporting more than four sessions.
- keek installing binds itself. keek still ships none; the developer adds the snippet.

## Anti-goals

- Reusing an Omarchy chord, even only on `keek`.
- A rail card or widget row naming a shortcut that isn't bound.

## Constraints

- On Hyprland 0.57.2, `hyprctl binds -j` on the developer's desktop shows Super+Ctrl+Alt+1 to 4 as unbound. Omarchy takes Super, Super+Shift, Super+Ctrl, Super+Alt (1 to 5) and Super+Shift+Alt with the number row.
- Omarchy binds the number row by keycode (`code:10` and up), so non-US layouts work. On a Czech layout the unshifted number row types ě, š, č and ř.
- Super+F1 to F4 is unreleased (CHANGELOG `Unreleased`), so no migration note is needed for it. The existing note telling 0.2.0 users to remove the Super+1 to 4 snippet stays.

## Approaches

1. **Super+Ctrl+Alt+1 to 4, chosen.** A direct jump on the number row, free everywhere. Its costs are three modifiers and a longer hint.
2. Super+[ and Super+] cycling. Free, with one modifier, but there's no direct jump and the per-card shortcut is lost.
3. Super+Alt+1 to 4 only on `keek`, with Omarchy's group-window action elsewhere. A comfortable chord, but it overrides an Omarchy bind on `keek` and breaks if Omarchy changes that bind.

## Design

The snippet in README and `docs/viewer.md`:

```lua
-- Super+Ctrl+Alt+1 to 4 show session 1 to 4 while the Agents Workspace is active.
for n = 1, 4 do
  hl.bind("SUPER + CTRL + ALT + code:" .. (9 + n), function()
    local workspace = hl.get_active_workspace()
    if workspace and workspace.name == "keek" then
      hl.dispatch(hl.dsp.event("keek-show " .. n))
    end
  end)
end
```

- The event (`keek-show <n>`) and the workspace check are unchanged. Only the chord changes.
- **Detection.** A session n counts as bound when `hyprctl binds -j` lists a bind outside any submap with modmask Super+Ctrl+Alt (64 + 4 + 8 = 76) and either keycode `9 + n` or key `n`. Super+F binds stop counting. Other modifier sets don't count.
- **Rail card hint.** The keycaps `Super` `Ctrl` `Alt` `<n>`, in the place `Super` `F<n>` takes today, shown only while that session's bind exists.
- **omarchy-keek.** The same detection rule in its model, and the same four keycaps on each session row. Its README and CHECKLIST name the new binds.
- **Docs.** README, `docs/viewer.md` (the binds paragraph, the detection paragraph and the `n` row of the bar.json table), `docs/specs/2026-11-26-bar-widget.md`, and the CHANGELOG `Changed` line reworded to the new chord.

## Left to the builder

- Keycap spacing on the rail card, if four keycaps don't fit beside the tick squares at the card's current width (check `docs/DESIGN.md`).
- Test names and where the detection rule lives (today it's `rail_view.rs`).
