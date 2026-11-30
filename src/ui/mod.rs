//! The main window: a slim title bar with two tabs over the timer and alarm views.

pub mod alarms;
pub mod field;
pub mod ring;
pub mod ruler;
pub mod sounds;
pub mod timer;

use crate::{
    engine::Engine,
    state::{self, Tab, WindowState},
    theme::{self, Tween},
};
use alarms::AlarmsView;
use gpui::{
    Animation, AnimationExt as _, Context, Div, Entity, FocusHandle, FontWeight, Hsla, KeyDownEvent,
    MouseButton, Stateful, Svg, Task, Window, WindowControlArea, div, ease_out_quint, prelude::*,
    px, svg,
};
use std::time::Duration;
use timer::TimerView;

pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(name).size(px(size)).flex_none().text_color(color)
}

/// A wide pill button.
pub fn pill(id: &'static str, label: impl Into<gpui::SharedString>, bg: Hsla, fg: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(52.0))
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_size(px(15.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .active(|s| s.opacity(0.75))
        .child(label.into())
}

/// A small round icon button.
pub fn icon_button(id: &'static str, name: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised()))
        .active(|s| s.opacity(0.7))
        .child(icon(name, 16.0, theme::dim()))
}

/// Fade and rise into place. Replays whenever `key` changes.
pub fn enter(key: &'static str, content: impl IntoElement) -> impl IntoElement {
    div().size_full().relative().child(content).with_animation(
        key,
        Animation::new(Duration::from_millis(280)).with_easing(ease_out_quint()),
        |el, t| el.opacity(t).top(px(10.0 * (1.0 - t))),
    )
}

/// The side margin every view lines up on. Buttons and switches sit on it by their outer edge.
pub const EDGE: f32 = 24.0;

const TAB_WIDTH: f32 = 74.0;

pub struct Root {
    engine: Entity<Engine>,
    tab: Tab,
    tab_x: Tween,
    timer: Entity<TimerView>,
    alarms: Entity<AlarmsView>,
    focus: FocusHandle,
    placement: WindowState,
    save: Option<Task<()>>,
}

impl Root {
    pub fn new(engine: Entity<Engine>, saved: WindowState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let timer = cx.new(|cx| TimerView::new(engine.clone(), focus.clone(), cx));
        let alarms = cx.new(|cx| AlarmsView::new(engine.clone(), focus.clone(), cx));
        focus.focus(window);
        cx.observe_window_bounds(window, |this, window, cx| this.remember(window, cx))
            .detach();
        Self {
            engine,
            tab: saved.tab,
            tab_x: Tween::at(if saved.tab == Tab::Timer { 0.0 } else { 1.0 }),
            timer,
            alarms,
            focus,
            placement: saved,
            save: None,
        }
    }

    /// Record where the window is, shortly after it stops moving.
    fn remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = crate::shell::handle_of(window);
        if window.is_maximized() || window.is_fullscreen() || handle.is_some_and(crate::shell::is_minimized) {
            return;
        }
        let bounds = window.bounds();
        self.placement = WindowState {
            x: Some(bounds.origin.x.into()),
            y: Some(bounds.origin.y.into()),
            w: Some(bounds.size.width.into()),
            h: Some(bounds.size.height.into()),
            frame: handle.and_then(crate::shell::frame),
            tab: self.tab,
        };
        let placement = self.placement;
        self.save = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            state::save(state::WINDOW_FILE, &placement);
        }));
    }

    fn select(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.tab_x.to(if tab == Tab::Timer { 0.0 } else { 1.0 }, 320.0);
        self.placement.tab = tab;
        state::save(state::WINDOW_FILE, &self.placement);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                let handled = match self.tab {
                    Tab::Timer => self.timer.update(cx, |view, cx| view.close_picker(cx)),
                    Tab::Alarms => self.alarms.update(cx, |view, cx| view.cancel_edit(cx)),
                };
                if !handled {
                    window.remove_window();
                }
            }
            // Not while typing in a field.
            "space" if self.tab == Tab::Timer && self.focus.is_focused(window) => {
                self.engine.update(cx, |engine, cx| engine.toggle_pause(cx));
            }
            _ => {}
        }
    }

    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |id: &'static str, label: &'static str, tab: Tab, this: &Self, cx: &mut Context<Self>| {
            div()
                .id(id)
                .w(px(TAB_WIDTH))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if this.tab == tab { theme::text() } else { theme::dim() })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.select(tab, cx)))
                .child(label)
        };
        div()
            .relative()
            .h(px(32.0))
            .p(px(3.0))
            .flex()
            .rounded_full()
            .bg(theme::surface())
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + self.tab_x.get() * TAB_WIDTH))
                    .w(px(TAB_WIDTH))
                    .h(px(26.0))
                    .rounded_full()
                    .bg(theme::raised()),
            )
            .child(tab("tab-timer", "Timer", Tab::Timer, self, cx))
            .child(tab("tab-alarms", "Alarms", Tab::Alarms, self, cx))
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tab_x.active() {
            window.request_animation_frame();
        }
        let content = match self.tab {
            Tab::Timer => enter("page-timer", self.timer.clone()).into_any_element(),
            Tab::Alarms => enter("page-alarms", self.alarms.clone()).into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg())
            .text_color(theme::text())
            .font_family(theme::FONT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| this.focus.focus(window)),
            )
            .child(
                div()
                    .h(px(56.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(EDGE))
                    .child(self.tabs(cx))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(
                        icon_button("close", "close").on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
    }
}
