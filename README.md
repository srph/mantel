# Mantel

Timer and alarm clock widget on Windows 11. Built with [GPUI](https://gpui.rs) and [Rainmeter](https://www.rainmeter.net).

A small widget sits next to the system tray and shows the time left, so it stays visible while the window is closed.

<img src="docs/window.png" width="380" alt="The Mantel window with a timer running">

<img src="docs/widget.png" alt="The widget next to the system tray">

- **Timer:** set a duration on a ruler, pause, add or remove five minutes, and stop with a second press.
- **Alarms:** one-off or repeating, each with its own sound, snooze and reminder time. Slide to stop when one rings.
- **Widget:** shows the running timer, or the time until the next alarm. Click to open, middle-click to pause, right-click to quit.

## Installation

You need Windows 11, [Rust](https://rustup.rs), [Rainmeter](https://www.rainmeter.net) and `make`.

```sh
git clone git@github.com:srph/mantel.git
cd mantel
make install
```

This builds the app, copies it to `%LOCALAPPDATA%\Mantel`, starts it at login and docks the widget. Open the window with `make start`, or by clicking the widget.

To remove it, run `make uninstall`. Your timers and alarms stay in `%APPDATA%\Mantel`.
