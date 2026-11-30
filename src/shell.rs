//! Windows glue: single-instance signalling and keeping the Rainmeter widget docked by the tray.

use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command as Process,
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, RECT, WAIT_OBJECT_0,
        },
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
        System::Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenProcess,
            PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            SetEvent, WaitForMultipleObjects,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, FindWindowExW, FindWindowW, GW_HWNDPREV,
                GetClassNameW, GetForegroundWindow, GetWindow, GetWindowRect,
                GetWindowTextW, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, IsWindowVisible,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
            },
        },
    },
    core::{PCWSTR, PWSTR, w},
};

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Show,
    Quit,
    Toggle,
}

const EVENTS: [(Command, PCWSTR); 3] = [
    (Command::Show, w!("Local\\mantel.show")),
    (Command::Quit, w!("Local\\mantel.quit")),
    (Command::Toggle, w!("Local\\mantel.toggle")),
];

struct SendHandles([HANDLE; 3]);
unsafe impl Send for SendHandles {}

/// Returns false if another instance is already running, after passing `command` to it.
pub fn claim_instance(command: Command) -> bool {
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\mantel.instance"));
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        if mutex.is_ok() && !already {
            // Held for the life of the process.
            return true;
        }
        let name = EVENTS
            .iter()
            .find(|(c, _)| *c as u8 == command as u8)
            .map(|(_, n)| *n)
            .unwrap_or(EVENTS[0].1);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, name) {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
        false
    }
}

/// Listen for commands from later launches (`mantel`, `mantel --toggle`, `mantel --quit`).
pub fn listen(tx: async_channel::Sender<Command>) {
    let handles = unsafe {
        SendHandles(EVENTS.map(|(_, name)| {
            CreateEventW(None, false, false, name).unwrap_or_default()
        }))
    };
    thread::spawn(move || {
        let handles = handles;
        loop {
            let hit = unsafe { WaitForMultipleObjects(&handles.0, false, INFINITE) };
            let index = hit.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            match EVENTS.get(index) {
                Some((command, _)) => {
                    if tx.send_blocking(*command).is_err() {
                        break;
                    }
                }
                None => thread::sleep(Duration::from_millis(500)),
            }
        }
    });
}

// ── Rainmeter widget docking ─────────────────────────────────────────────────

const SKIN_SUFFIX: &str = "\\Mantel\\Widget\\Widget.ini";
const SKIN_CONFIG: &str = "Mantel\\Widget";
/// Gap between the widget and the tray, in pixels at 100% scale.
const GAP: f32 = 4.0;

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn rect_of(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    Some(rect)
}

/// The widget's window, with the path of its skin file.
fn find_skin() -> Option<(HWND, PathBuf)> {
    let mut prev: Option<HWND> = None;
    loop {
        let hwnd = unsafe { FindWindowExW(None, prev, w!("RainmeterMeterWindow"), None).ok()? };
        let title = title_of(hwnd);
        if title.ends_with(SKIN_SUFFIX) {
            return Some((hwnd, PathBuf::from(title)));
        }
        prev = Some(hwnd);
    }
}

fn process_path(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

fn bang(rainmeter: &PathBuf, args: &[&str]) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Process::new(rainmeter)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// True when `skin` sits behind the taskbar in the window stack.
fn is_behind(skin: HWND, taskbar: HWND) -> bool {
    let mut above = skin;
    for _ in 0..400 {
        match unsafe { GetWindow(above, GW_HWNDPREV) } {
            Ok(next) if next == taskbar => return true,
            Ok(next) => above = next,
            Err(_) => return false,
        }
    }
    false
}

/// True when the foreground window covers the taskbar's whole monitor (video, game, slideshow).
fn fullscreen_app(taskbar: HWND, skin: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == taskbar || fg == skin {
            return false;
        }
        let class = class_of(fg);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "RainmeterMeterWindow" | "XamlExplorerHostIslandWindow"
        ) {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(taskbar, MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool() {
            return false;
        }
        let Some(r) = rect_of(fg) else { return false };
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

#[derive(Default)]
struct Dock {
    position: Option<(i32, i32)>,
    scale: Option<u32>,
    hidden: Option<bool>,
}

impl Dock {
    fn tick(&mut self) -> Option<()> {
        let (skin, skin_path) = find_skin()?;
        let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok()? };
        let tray = unsafe { FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None).ok()? };
        let (bar, tray_rect) = (rect_of(taskbar)?, rect_of(tray)?);
        let rainmeter = process_path(skin)?;

        // Match the skin's size to the taskbar's display scaling.
        let dpi = unsafe { GetDpiForWindow(taskbar) }.max(96);
        if self.scale != Some(dpi) {
            self.scale = Some(dpi);
            let scale_file = skin_path.parent()?.parent()?.join("@Resources").join("scale.inc");
            let wanted = format!("[Variables]\r\nScale={:.4}\r\n", dpi as f32 / 96.0);
            if fs::read_to_string(&scale_file).ok().as_deref() != Some(wanted.as_str()) {
                let _ = fs::write(&scale_file, wanted);
                bang(&rainmeter, &["!Refresh", SKIN_CONFIG]);
                self.position = None;
                return Some(());
            }
        }

        // Right edge just left of the tray, centred on the taskbar.
        let gap = (GAP * dpi as f32 / 96.0).round() as i32;
        let target = (tray_rect.left - gap, (bar.top + bar.bottom) / 2);
        if self.position != Some(target) {
            self.position = Some(target);
            bang(
                &rainmeter,
                &[
                    "!SetWindowPosition",
                    &target.0.to_string(),
                    &target.1.to_string(),
                    "100%",
                    "50%",
                    SKIN_CONFIG,
                ],
            );
        }

        // Hide through Rainmeter: it shows its window again on the next update after a plain
        // `ShowWindow`. Unknown at first, so a skin left hidden by an earlier run comes back.
        let hide = fullscreen_app(taskbar, skin);
        if self.hidden != Some(hide) {
            self.hidden = Some(hide);
            bang(&rainmeter, &[if hide { "!Hide" } else { "!Show" }, SKIN_CONFIG]);
        }

        if !hide && unsafe { IsWindowVisible(skin).as_bool() } && is_behind(skin, taskbar) {
            unsafe {
                let _ = SetWindowPos(
                    skin,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        Some(())
    }
}

/// Keep the widget beside the tray, above the taskbar, and out of the way of fullscreen apps.
pub fn dock_widget() {
    thread::spawn(|| {
        let mut dock = Dock::default();
        loop {
            dock.tick();
            thread::sleep(Duration::from_millis(300));
        }
    });
}

// ── Window dressing ──────────────────────────────────────────────────────────

/// A window's native handle as a plain number, so it can be carried into a deferred task.
pub fn handle_of(window: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut _)
}

/// The window's outer rectangle in physical pixels: left, top, width, height.
pub fn frame(handle: isize) -> Option<[i32; 4]> {
    let rect = rect_of(hwnd(handle))?;
    Some([rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top])
}

/// Minimized windows sit far off-screen, so their position is not worth keeping.
pub fn is_minimized(handle: isize) -> bool {
    unsafe { IsIconic(hwnd(handle)).as_bool() }
}

/// Put a window back exactly where `frame` found it.
///
/// Call the functions below from a spawned task, not from inside a GPUI update: they send
/// window messages synchronously, and GPUI's handlers need the app to be free.
pub fn place(handle: isize, [x, y, w, h]: [i32; 4]) {
    unsafe {
        let _ = SetWindowPos(hwnd(handle), None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Replace the system accent outline with a quiet one that suits the dark surface.
pub fn soften_border(handle: isize) {
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
    // COLORREF is 0x00BBGGRR.
    let colour: u32 = 0x0030_2C2C;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(handle), DWMWA_BORDER_COLOR, &colour as *const u32 as *const _, 4);
    }
}

/// Keep a popup above other windows without taking focus.
pub fn float(handle: isize) {
    soften_border(handle);
    unsafe {
        let _ = SetWindowPos(
            hwnd(handle),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}
