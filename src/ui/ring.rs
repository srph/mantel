//! The small windows that appear by the tray: the ringing alarm with its slide-to-stop, and
//! the quiet heads-up before an alarm.

use super::icon;
use crate::{
    engine::{Engine, Ring},
    fmt,
    theme::{self, Tween},
};
use gpui::{
    Animation, AnimationExt as _, Context, DispatchPhase, Entity, FontWeight, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Subscription, Transformation, Window, canvas,
    div, ease_out_quint, prelude::*, pulsating_between, px, radians, relative,
};
use std::{f32::consts::TAU, time::Duration};

pub const WIDTH: f32 = 340.0;
pub const HEIGHT: f32 = 196.0;
const PAD: f32 = 18.0;
const KNOB: f32 = 46.0;
const INSET: f32 = 4.0;
const TRAVEL: f32 = WIDTH - 2.0 * PAD - KNOB - 2.0 * INSET;

pub struct RingView {
    engine: Entity<Engine>,
    /// Knob offset while dragging, and the pointer's grab point within the knob.
    drag: Option<(f32, f32)>,
    rest: Tween,
    _sub: Subscription,
}

impl RingView {
    pub fn new(engine: Entity<Engine>, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&engine, |_, _, cx| cx.notify());
        Self {
            engine,
            drag: None,
            rest: Tween::at(0.0),
            _sub: sub,
        }
    }

    fn grab(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let x = f32::from(event.position.x) - PAD - INSET;
        let knob = self.rest.get();
        if x >= knob - 8.0 && x <= knob + KNOB + 8.0 {
            self.drag = Some((knob, x - knob));
            cx.notify();
        }
    }

    fn slide(&mut self, x: f32, cx: &mut Context<Self>) {
        if let Some((offset, grab)) = self.drag.as_mut() {
            *offset = (x - PAD - INSET - *grab).clamp(0.0, TRAVEL);
            cx.notify();
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        let Some((offset, _)) = self.drag.take() else {
            return;
        };
        if offset >= TRAVEL * 0.82 {
            self.rest.set(0.0);
            self.engine.update(cx, |engine, cx| engine.stop_ring(cx));
        } else {
            self.rest.set(offset);
            self.rest.spring_to(0.0, 460.0);
        }
        cx.notify();
    }

    fn slider(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.rest.active() {
            window.request_animation_frame();
        }
        let offset = self.drag.map(|(o, _)| o).unwrap_or_else(|| self.rest.get()).max(0.0);
        let progress = (offset / TRAVEL).clamp(0.0, 1.0);
        let entity = cx.entity();

        let hint = div()
            .absolute()
            .inset_0()
            .pl(px(KNOB * 0.6))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.5))
            .text_color(theme::dim().opacity(1.0 - (progress * 2.2).min(1.0)))
            .child(div().child("slide to stop").with_animation(
                "hint",
                Animation::new(Duration::from_millis(2200))
                    .repeat()
                    .with_easing(pulsating_between(0.45, 1.0)),
                |el, t| el.opacity(t),
            ));

        div()
            .relative()
            .w_full()
            .h(px(KNOB + 2.0 * INSET))
            .rounded_full()
            .bg(theme::bg())
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event, _, cx| this.grab(event, cx)))
            .child(
                // The trail the knob leaves behind.
                div()
                    .absolute()
                    .top(px(INSET))
                    .left(px(INSET))
                    .w(px(offset + KNOB))
                    .h(px(KNOB))
                    .rounded_full()
                    .bg(theme::accent().opacity(0.16 * progress)),
            )
            .child(hint)
            .child(
                div()
                    .absolute()
                    .top(px(INSET))
                    .left(px(INSET + offset))
                    .size(px(KNOB))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme::accent())
                    .cursor_pointer()
                    .child(icon("chevrons", 18.0, theme::on_accent())),
            )
            .child(
                // Follow the pointer anywhere in the window once the knob is held.
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        window.on_mouse_event({
                            let entity = entity.clone();
                            move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase == DispatchPhase::Bubble {
                                    entity.update(cx, |this, cx| this.slide(f32::from(event.position.x), cx));
                                }
                            }
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                                entity.update(cx, |this, cx| this.release(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}

fn card() -> gpui::Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme::surface())
        .text_color(theme::text())
        .font_family(theme::FONT)
}

impl Render for RingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        
        let Some(ring) = self.engine.read(cx).ringing.front().cloned() else {
            return div().into_any_element();
        };
        let (glyph, label, title, suffix, snooze) = match ring {
            Ring::Timer { total_ms, label } => (
                "timer",
                if label.is_empty() { format!("{} timer", fmt::words(total_ms / 60_000)) } else { label },
                "Time's up".to_string(),
                "",
                None,
            ),
            Ring::Alarm { hour, minute, snooze_min, label, .. } => {
                let (time, meridiem) = fmt::clock(hour, minute);
                let label = if label.is_empty() { "Alarm".to_string() } else { label };
                ("bell", label, time, meridiem, Some(snooze_min))
            }
        };

        let bell = icon(glyph, 16.0, theme::accent()).with_animation(
            "ring-glyph",
            Animation::new(Duration::from_millis(1700)).repeat(),
            |svg, t| {
                // A short shake, then stillness.
                let shake = (t * TAU * 5.0).sin() * (1.0 - (t * 2.4).min(1.0));
                svg.with_transformation(Transformation::rotate(radians(shake * 0.38)))
            },
        );

        card()
            .p(px(PAD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(30.0))
                    .gap(px(8.0))
                    .child(bell)
                    .child(div().text_size(px(13.0)).text_color(theme::dim()).child(label))
                    .child(div().flex_1())
                    .when_some(snooze, |row, minutes| {
                        row.child(
                            div()
                                .id("snooze")
                                .h(px(30.0))
                                .px(px(13.0))
                                .flex()
                                .items_center()
                                .rounded_full()
                                .bg(theme::raised())
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.85))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.engine.update(cx, |engine, cx| engine.snooze_ring(cx));
                                }))
                                .child(format!("Snooze {minutes}m")),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_end()
                    .pb(px(14.0))
                    .child(
                        div()
                            .text_size(px(46.0))
                            .line_height(relative(1.0))
                            .font_weight(FontWeight::LIGHT)
                            .child(title),
                    )
                    .child(
                        div()
                            .ml(px(6.0))
                            .mb(px(5.0))
                            .text_size(px(16.0))
                            .text_color(theme::dim())
                            .child(suffix),
                    ),
            )
            .child(self.slider(window, cx))
            .with_animation(
                "ring-in",
                Animation::new(Duration::from_millis(320)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
            .into_any_element()
    }
}

// ── Heads-up before an alarm ─────────────────────────────────────────────────

pub const TOAST_WIDTH: f32 = 280.0;
pub const TOAST_HEIGHT: f32 = 68.0;

pub struct Toast {
    title: String,
    detail: String,
}

impl Toast {
    pub fn new(hour: u32, minute: u32, minutes: u32, label: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            let _ = cx.update(|window, _| window.remove_window());
        })
        .detach();
        Self {
            title: format!("Alarm in {}", fmt::words(minutes as i64)),
            detail: match fmt::clock_string(hour, minute) {
                time if label.is_empty() => time,
                time => format!("{time} \u{00B7} {label}"),
            },
        }
    }
}

impl Render for Toast {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        card()
            .id("toast")
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .px(px(20.0))
            .cursor_pointer()
            .on_click(|_, window, _| window.remove_window())
            .child(icon("bell", 18.0, theme::accent()))
            .child(
                div()
                    .child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).child(self.title.clone()))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::dim())
                            .child(self.detail.clone()),
                    ),
            )
            .with_animation(
                "toast-in",
                Animation::new(Duration::from_millis(320)).with_easing(ease_out_quint()),
                |el, t| el.opacity(t),
            )
    }
}
