//! The countdown tab: pick a duration on the ruler, then watch the ring run down.

use super::{
    EDGE, enter,
    field::{Field, FieldEvent},
    pill,
    ruler::{Ruler, RulerEvent, RulerKind},
    sounds::{self, PickerEvent, SoundPicker},
};
use crate::{
    engine::{Engine, now_ms},
    fmt,
    theme::{self, Tween},
};
use gpui::{
    Animation, AnimationExt as _, Bounds, Context, Div, Entity, FocusHandle, FontWeight, Hsla, PathBuilder,
    Pixels, Point, Stateful, Subscription, Window, canvas, div, fill, point, prelude::*,
    pulsating_between, px, relative, size,
};
use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

const PRESETS: [u32; 5] = [25, 60, 240, 360, 480];
const MAX_MINUTES: f32 = 720.0;
const RING: f32 = 236.0;
const STROKE: f32 = 5.0;
/// Share of the timer left at which the ring turns from blue to orange.
const LOW: f32 = 0.25;

pub struct TimerView {
    engine: Entity<Engine>,
    ruler: Entity<Ruler>,
    /// When Stop was first pressed. A second press confirms.
    armed: Option<Instant>,
    armed_t: Tween,
    /// 0 while the ring is blue, 1 once a quarter is left and it turns orange.
    warm: Tween,
    /// The sound list, while it is open over the setup screen.
    picker: Option<(Entity<SoundPicker>, Subscription)>,
    label: Entity<Field>,
    _subs: [Subscription; 3],
}

impl TimerView {
    pub fn new(engine: Entity<Engine>, back: FocusHandle, cx: &mut Context<Self>) -> Self {
        let (minutes, text) = {
            let state = &engine.read(cx).state;
            (state.timer_minutes, state.timer_label.clone())
        };
        let ruler = cx.new(|_| Ruler::new(RulerKind::Duration { max: MAX_MINUTES }, minutes));
        let label = cx.new(|cx| {
            let mut field = Field::new("Label", back, cx);
            field.set_text(&text, cx);
            field
        });
        let subs = [
            cx.subscribe(&label, |this: &mut Self, label, _: &FieldEvent, cx| {
                let text = label.read(cx).text().to_string();
                this.engine.update(cx, |engine, _| engine.set_timer_label(&text));
            }),
            cx.observe(&engine, |_, _, cx| cx.notify()),
            cx.subscribe(&ruler, |this: &mut Self, ruler, _: &RulerEvent, cx| {
                let minutes = ruler.read(cx).minutes();
                this.engine.update(cx, |engine, _| engine.set_timer_minutes(minutes));
                cx.notify();
            }),
        ];
        Self {
            engine,
            ruler,
            armed: None,
            armed_t: Tween::at(0.0),
            warm: Tween::at(0.0),
            picker: None,
            label,
            _subs: subs,
        }
    }

    fn open_picker(&mut self, cx: &mut Context<Self>) {
        let current = self.engine.read(cx).state.timer_sound;
        let picker = cx.new(|_| SoundPicker::new(current));
        let sub = cx.subscribe(&picker, |this: &mut Self, _, event: &PickerEvent, cx| {
            match *event {
                PickerEvent::Picked(sound) => {
                    this.engine.update(cx, |engine, cx| engine.set_timer_sound(sound, cx));
                }
                PickerEvent::Close => this.picker = None,
            }
            cx.notify();
        });
        self.picker = Some((picker, sub));
        cx.notify();
    }

    /// Leave the sound list. Returns false if it wasn't open.
    pub fn close_picker(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = self.picker.take().is_some();
        if was_open {
            cx.notify();
        }
        was_open
    }

    fn disarm(&mut self, cx: &mut Context<Self>) {
        if self.armed.take().is_some() {
            self.armed_t.to(0.0, 220.0);
            cx.notify();
        }
    }

    fn press_stop(&mut self, cx: &mut Context<Self>) {
        match self.armed {
            // Ignore the second half of a double-click.
            Some(at) if at.elapsed() < Duration::from_millis(350) => {}
            Some(_) => {
                self.armed = None;
                self.armed_t.set(0.0);
                self.engine.update(cx, |engine, cx| engine.stop_timer(cx));
            }
            None => {
                let at = Instant::now();
                self.armed = Some(at);
                self.armed_t.to(1.0, 240.0);
                cx.notify();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_secs(4)).await;
                    let _ = this.update(cx, |this, cx| {
                        if this.armed == Some(at) {
                            this.disarm(cx);
                        }
                    });
                })
                .detach();
            }
        }
    }

    fn setup(&mut self, cx: &mut Context<Self>) -> Div {
        let minutes = self.ruler.read(cx).minutes();
        let ends = fmt::clock_at(now_ms() + minutes as i64 * 60_000);

        let preset = |minutes_for: u32, cx: &mut Context<Self>| {
            let selected = minutes == minutes_for;
            div()
                .id(("preset", minutes_for))
                .h(px(30.0))
                .px(px(13.0))
                .flex()
                .items_center()
                .rounded_full()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .bg(if selected { theme::raised() } else { theme::surface() })
                .text_color(if selected { theme::text() } else { theme::dim() })
                .cursor_pointer()
                .hover(|s| s.text_color(theme::text()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ruler.update(cx, |ruler, cx| ruler.set(minutes_for, true, cx));
                }))
                .child(fmt::words(minutes_for as i64))
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .child(div().flex_1())
            .child(big_duration(minutes))
            .child(
                div()
                    .mt(px(4.0))
                    .text_size(px(13.0))
                    .text_color(theme::dim())
                    .child(format!("Ends {ends}")),
            )
            .child(div().mt(px(26.0)).w_full().child(self.ruler.clone()))
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .gap(px(8.0))
                    .children(PRESETS.map(|m| preset(m, cx))),
            )
            .child(
                div()
                    .mt(px(14.0))
                    .flex()
                    .gap(px(8.0))
                    .child(div().w(px(150.0)).child(self.label.clone()))
                    .child(
                        sounds::chip("sound", self.engine.read(cx).state.timer_sound, true)
                            .on_click(cx.listener(|this, _, _, cx| this.open_picker(cx))),
                    ),
            )
            .child(div().flex_1())
            .child(
                div().w_full().flex().px(px(EDGE)).pb(px(EDGE)).child(
                    pill("start", "Start", theme::accent(), theme::on_accent()).on_click(cx.listener(
                        move |this, _, _, cx| {
                            let minutes = this.ruler.read(cx).minutes();
                            this.engine.update(cx, |engine, cx| engine.start_timer(minutes, cx));
                        },
                    )),
                ),
            )
    }

    fn running(&mut self, remaining: i64, total: i64, paused: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.armed_t.active() {
            window.request_animation_frame();
        }
        // Short timers move visibly every frame; long ones only need the per-second tick.
        if !paused && total <= 10 * 60_000 {
            window.request_animation_frame();
        }
        let fraction = (remaining as f32 / total.max(1) as f32).clamp(0.0, 1.0);
        let warm = if fraction <= LOW { 1.0 } else { 0.0 };
        if self.warm.target() != warm {
            self.warm.to(warm, 600.0);
        }
        if self.warm.active() {
            window.request_animation_frame();
        }
        let arc = if paused {
            theme::faint()
        } else {
            theme::mix(theme::blue(), theme::accent(), self.warm.get())
        };
        let label = self.engine.read(cx).state.timer_label.clone();
        let caption = if paused {
            "Paused".to_string()
        } else {
            fmt::clock_at(now_ms() + remaining)
        };

        let time = div()
            .text_size(px(50.0))
            .line_height(relative(1.1))
            .font_weight(FontWeight::LIGHT)
            .child(fmt::hms(remaining));
        let time = if paused {
            time.with_animation(
                "paused-pulse",
                Animation::new(Duration::from_millis(1800))
                    .repeat()
                    .with_easing(pulsating_between(0.35, 1.0)),
                |el, t| el.opacity(t),
            )
            .into_any_element()
        } else {
            time.into_any_element()
        };

        let nudge = |id: &'static str, label: &'static str, delta: i64, cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(px(30.0))
                .px(px(13.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(theme::surface())
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::dim())
                .cursor_pointer()
                .hover(|s| s.text_color(theme::text()))
                .active(|s| s.bg(theme::raised()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine.update(cx, |engine, cx| engine.add_minutes(delta, cx));
                }))
                .child(label)
        };

        let t = self.armed_t.get();
        let armed = self.armed.is_some();
        let left: Stateful<Div> = if armed {
            pill("keep", "Keep", theme::raised(), theme::text())
                .on_click(cx.listener(|this, _, _, cx| this.disarm(cx)))
        } else {
            pill(
                "pause",
                if paused { "Resume" } else { "Pause" },
                theme::raised(),
                theme::text(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.engine.update(cx, |engine, cx| engine.toggle_pause(cx));
            }))
        };
        let stop = pill(
            "stop",
            "Stop",
            theme::mix(theme::raised(), theme::danger(), t),
            theme::mix(theme::danger(), gpui::white(), t),
        )
        .on_click(cx.listener(|this, _, _, cx| this.press_stop(cx)));

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .child(div().flex_1())
            .child(
                div()
                    .relative()
                    .size(px(RING))
                    .child(ring(fraction, arc))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .when(!label.is_empty(), |d| {
                                d.child(
                                    div()
                                        .mb(px(2.0))
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::dim())
                                        .child(label),
                                )
                            })
                            .child(time)
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(13.0))
                                    .text_color(theme::dim())
                                    .child(caption),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(22.0))
                    .flex()
                    .gap(px(8.0))
                    .child(nudge("minus", "\u{2212}5m", -5, cx))
                    .child(nudge("plus", "+5m", 5, cx)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(10.0))
                    .px(px(EDGE))
                    .pb(px(EDGE))
                    .child(left)
                    .child(stop),
            )
    }
}

/// "6h 00m" with large light numerals and small units.
pub fn big_duration(minutes: u32) -> Div {
    let (h, m) = (minutes / 60, minutes % 60);
    let number = |text: String| {
        div()
            .text_size(px(72.0))
            .line_height(relative(1.0))
            .font_weight(FontWeight::LIGHT)
            .child(text)
    };
    let unit = |text: &'static str| {
        div()
            .ml(px(3.0))
            .mb(px(11.0))
            .text_size(px(22.0))
            .text_color(theme::dim())
            .child(text)
    };
    div()
        .flex()
        .items_end()
        .justify_center()
        .when(h > 0, |d| {
            d.child(number(h.to_string()))
                .child(unit("h").mr(px(12.0)))
                .child(number(format!("{m:02}")))
                .child(unit("m"))
        })
        .when(h == 0, |d| d.child(number(m.to_string())).child(unit("m")))
}

fn on_circle(center: Point<Pixels>, radius: f32, turn: f32) -> Point<Pixels> {
    let angle = turn * TAU;
    point(
        center.x + px(radius * angle.sin()),
        center.y - px(radius * angle.cos()),
    )
}

fn arc(window: &mut Window, center: Point<Pixels>, radius: f32, from: f32, to: f32, color: Hsla, caps: bool) {
    let steps = (((to - from) * 260.0).ceil() as usize).max(2);
    let mut path = PathBuilder::stroke(px(STROKE));
    for i in 0..=steps {
        let p = on_circle(center, radius, from + (to - from) * i as f32 / steps as f32);
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    if caps {
        for turn in [from, to] {
            let cap = Bounds::centered_at(on_circle(center, radius, turn), size(px(STROKE), px(STROKE)));
            window.paint_quad(fill(cap, color).corner_radii(px(STROKE / 2.0)));
        }
    }
}

/// The remaining share of the ring, emptying clockwise from the top.
fn ring(fraction: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = f32::from(bounds.size.width) / 2.0 - STROKE;
            arc(window, center, radius, 0.0, 1.0, theme::surface(), false);
            if fraction > 0.002 {
                arc(window, center, radius, 1.0 - fraction, 1.0, color, true);
            }
        },
    )
    .size_full()
}

impl Render for TimerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.engine.read(cx).countdown() {
            None => {
                if self.armed.is_some() {
                    self.armed = None;
                    self.armed_t.set(0.0);
                }
                match &self.picker {
                    Some((picker, _)) => enter("timer-sound", picker.clone()).into_any_element(),
                    None => enter("timer-setup", self.setup(cx)).into_any_element(),
                }
            }
            Some((remaining, total, paused)) => {
                self.picker = None;
                enter("timer-running", self.running(remaining, total, paused, window, cx)).into_any_element()
            }
        }
    }
}
