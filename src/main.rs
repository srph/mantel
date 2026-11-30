#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod engine;
mod fmt;
mod shell;
mod sound;
mod state;
mod theme;
mod ui;

use engine::{Engine, EngineEvent};
use gpui::{
    App, AppContext as _, Application, Bounds, DisplayId, Entity, Global, Pixels, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    point, prelude::*, px, size,
};
use shell::Command;
use state::WindowState;
use ui::{
    Root,
    ring::{self, RingView, Toast},
};

const DEFAULT_SIZE: (f32, f32) = (380.0, 680.0);
const MIN_SIZE: (f32, f32) = (350.0, 640.0);
/// Space kept clear above the bottom edge of the screen for the taskbar.
const TASKBAR: f32 = 48.0;
const MARGIN: f32 = 12.0;

struct Shared {
    engine: Entity<Engine>,
    main: Option<WindowHandle<Root>>,
    ring: Option<WindowHandle<RingView>>,
}

impl Global for Shared {}

/// An invisible window that keeps the app alive while the main window is closed.
struct Keepalive;

impl Render for Keepalive {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

fn popup(bounds: Bounds<Pixels>, display: Option<DisplayId>, show: bool) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: display,
        ..Default::default()
    }
}

/// Bounds for a popup sitting in the bottom-right corner, just above the taskbar.
fn corner(width: f32, height: f32, cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
    match cx.primary_display() {
        Some(display) => {
            let screen = display.bounds();
            let origin = point(
                screen.right() - px(width + MARGIN),
                screen.bottom() - px(height + TASKBAR + MARGIN),
            );
            (Bounds::new(origin, size(px(width), px(height))), Some(display.id()))
        }
        None => (Bounds::centered(None, size(px(width), px(height)), cx), None),
    }
}

/// Where the main window was last time, if that spot is still on a connected display.
fn restored_bounds(saved: &WindowState, cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
    if let (Some(x), Some(y), Some(w), Some(h)) = (saved.x, saved.y, saved.w, saved.h) {
        // A window smaller than the current minimum was saved by an older build; give it the default.
        let fit = |saved: f32, min: f32, default: f32| if saved < min { default } else { saved };
        let bounds = Bounds::new(
            point(px(x), px(y)),
            size(
                px(fit(w, MIN_SIZE.0, DEFAULT_SIZE.0)),
                px(fit(h, MIN_SIZE.1, DEFAULT_SIZE.1)),
            ),
        );
        for display in cx.displays() {
            let visible = display.bounds().intersect(&bounds);
            if visible.size.width > px(160.0) && visible.size.height > px(120.0) {
                return (bounds, Some(display.id()));
            }
        }
    }
    let default = size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1));
    (Bounds::centered(None, default, cx), None)
}

/// Apply native window tweaks once GPUI has finished opening the window. They send window
/// messages synchronously, so they must run outside the current update.
fn after_open(window: &Window, cx: &mut App, tweak: impl FnOnce(isize) + 'static) {
    if let Some(handle) = shell::handle_of(window) {
        cx.spawn(async move |_| tweak(handle)).detach();
    }
}

fn open_main(cx: &mut App) {
    if let Some(handle) = cx.global::<Shared>().main {
        if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    let engine = cx.global::<Shared>().engine.clone();
    let saved: WindowState = state::load(state::WINDOW_FILE);
    let (bounds, display) = restored_bounds(&saved, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Mantel".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        display_id: display,
        window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
        app_id: Some("mantel".into()),
        ..Default::default()
    };
    let handle = cx
        .open_window(options, |window, cx| {
            // The exact frame only applies when the saved spot is still on a display and big enough.
            let fits = saved.w.zip(saved.h).is_some_and(|(w, h)| w >= MIN_SIZE.0 && h >= MIN_SIZE.1);
            let frame = saved.frame.filter(|_| display.is_some() && fits);
            after_open(window, cx, move |handle| {
                shell::soften_border(handle);
                if let Some(frame) = frame {
                    shell::place(handle, frame);
                }
            });
            cx.new(|cx| Root::new(engine, saved, window, cx))
        })
        .ok();
    cx.global_mut::<Shared>().main = handle;
    cx.activate(true);
}

/// Show the ring window while something is ringing; close it when the queue empties.
fn sync_ring(cx: &mut App) {
    let engine = cx.global::<Shared>().engine.clone();
    let ringing = !engine.read(cx).ringing.is_empty();
    let open = cx
        .global::<Shared>()
        .ring
        .filter(|handle| handle.update(cx, |_, _, _| ()).is_ok());

    match (ringing, open) {
        (true, None) => {
            let (bounds, display) = corner(ring::WIDTH, ring::HEIGHT, cx);
            let handle = cx
                .open_window(popup(bounds, display, true), |window, cx| {
                    after_open(window, cx, shell::float);
                    cx.new(|cx| RingView::new(engine, cx))
                })
                .ok();
            cx.global_mut::<Shared>().ring = handle;
        }
        (false, Some(handle)) => {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.global_mut::<Shared>().ring = None;
        }
        _ => {}
    }
}

fn show_toast(hour: u32, minute: u32, minutes: u32, label: String, cx: &mut App) {
    sound::ping();
    let (mut bounds, display) = corner(ring::TOAST_WIDTH, ring::TOAST_HEIGHT, cx);
    if cx.global::<Shared>().ring.is_some() {
        // Sit above the ring window rather than on top of it.
        bounds.origin.y -= px(ring::HEIGHT + MARGIN);
    }
    let _ = cx.open_window(popup(bounds, display, true), |window, cx| {
        after_open(window, cx, shell::float);
        cx.new(|cx| Toast::new(hour, minute, minutes, label, window, cx))
    });
}

fn run(command: Command, cx: &mut App) {
    match command {
        Command::Show => open_main(cx),
        Command::Quit => cx.quit(),
        Command::Toggle => {
            let engine = cx.global::<Shared>().engine.clone();
            engine.update(cx, |engine, cx| engine.toggle_pause(cx));
        }
    }
}

fn main() {
    let has = |flag: &str| std::env::args().skip(1).any(|arg| arg == flag);
    let command = if has("--quit") {
        Command::Quit
    } else if has("--toggle") {
        Command::Toggle
    } else {
        Command::Show
    };
    // A second launch hands its command to the running copy and exits.
    if !shell::claim_instance(command) || has("--quit") {
        return;
    }
    let background = has("--background") || has("--toggle");

    let (tx, rx) = async_channel::unbounded();
    shell::listen(tx);

    Application::new().with_assets(assets::Assets).run(move |cx: &mut App| {
        let engine = cx.new(Engine::new);
        cx.set_global(Shared {
            engine: engine.clone(),
            main: None,
            ring: None,
        });

        let hidden = Bounds::new(point(px(0.0), px(0.0)), size(px(1.0), px(1.0)));
        let _ = cx.open_window(popup(hidden, None, false), |_, cx| cx.new(|_| Keepalive));

        cx.subscribe(&engine, |_, event: &EngineEvent, cx| match event {
            EngineEvent::RingChanged => sync_ring(cx),
            EngineEvent::Reminder { hour, minute, minutes, label } => {
                show_toast(*hour, *minute, *minutes, label.clone(), cx)
            }
        })
        .detach();

        cx.spawn(async move |cx| {
            while let Ok(command) = rx.recv().await {
                if cx.update(|cx| run(command, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        shell::dock_widget();
        if !background {
            open_main(cx);
        }
    });
}
