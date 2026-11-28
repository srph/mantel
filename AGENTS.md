# Mantel

A countdown timer and alarm clock for Windows 11. It has two parts:

- **The app** (`src/`): a Rust process that owns the timer and alarms, plays the sounds, and shows a small window for managing them. It keeps running when the window is closed.
- **The widget** (`rainmeter/Mantel/`): a Rainmeter skin docked left of the system tray. It only displays what the app writes to `widget.json`.

## Tech stack

- Rust, edition 2024.
- [GPUI](https://gpui.rs) 0.2 for the window and all drawing.
- The `windows` crate for Win32: single instance, window placement, docking the widget, sound.
- Rainmeter with a Lua script for the widget.
- PowerShell for the install scripts, run through `make`.
- Data is plain JSON in `%APPDATA%\Mantel`: `state.json`, `window.json` and `widget.json`.

## Commands

| Command | What it does |
| --- | --- |
| `make dev` | Run from source. |
| `make build` | Release build at `target/release/mantel.exe`. |
| `make install` | Build, copy to `%LOCALAPPDATA%\Mantel`, start at login, install the widget. |
| `make start` | Open the window of the installed app. |
| `make uninstall` | Remove the app, autostart entry, shortcut and widget. Data is kept. |
| `mantel.exe --quit` | Stop the running app. |
| `mantel.exe --toggle` | Pause or resume the timer. |

There are no tests. Check changes with `cargo build` and by running the app.

## Layout

- `src/main.rs`: startup, windows, commands from later launches.
- `src/engine.rs`: timer and alarm logic, ringing, and everything written to disk.
- `src/state.rs`: the persisted types and atomic file writes.
- `src/shell.rs`: Win32 code, including the thread that docks the widget.
- `src/ui/`: the views. `ruler.rs` is the drag ruler, `sounds.rs` is the sound list, `ring.rs` is the ringing card and the reminder.
- `src/theme.rs`: colours, font and the `Tween` used for animation.
- `build.rs`: embeds the icon and the version info Windows shows as the app's name.
- `rainmeter/Mantel/@Resources/mantel.lua`: reads `widget.json` and formats the widget text.

## Guidelines

- **Name it Mantel where people see it.** Window title, folders in `%APPDATA%` and `%LOCALAPPDATA%`, the Start menu, the startup entry, the Rainmeter skin and all prose use `Mantel`. Things developers type stay lowercase: the repo, the crate, `mantel.exe`, file names in the repo and internal identifiers.
- **Keep it minimal.** The design goal is minimal, subtle and pretty. Animations are short and quiet.
- **Keep UI text short.** Labels are a word or two. Don't add helper text, hints or explanations.
- **Use the theme.** Take colours and the font from `theme.rs`. Don't hardcode new ones in views.
- **Change `widget.json` in both places.** `Engine` writes it and `mantel.lua` reads it. A new mode or field needs both.
- **Store times as timestamps.** The timer is an end time in milliseconds, aligned to a whole second so the app and widget tick together. Don't store a counter.
- **Call Win32 outside GPUI updates.** Calls that send window messages, such as `SetWindowPos`, must run from `cx.spawn`. See `after_open` in `main.rs`.
- **Keep the keepalive window.** GPUI quits when the last window closes, so a hidden window keeps the app alive.
- **Quit the app before building.** A running `mantel.exe` locks the file. Run `mantel.exe --quit` first. `make install` does this itself.
- **Scripts may run in 32-bit PowerShell.** GnuWin32 `make` starts the 32-bit one, where `$env:ProgramFiles` is the x86 folder. Use `$env:ProgramW6432`.
- **Avoid new dependencies.** Sounds are a chime generated in code plus the alarm sounds in `%WINDIR%\Media`, played with `PlaySoundW`. Icons are embedded SVGs.
