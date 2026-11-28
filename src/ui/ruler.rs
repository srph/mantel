//! The drag ruler used to set a duration or a time of day.

use crate::theme::{self, Tween};
use gpui::{
    App, Bounds, Context, CursorStyle, DispatchPhase, EventEmitter, HitboxBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta, ScrollWheelEvent, TextRun,
    Window, canvas, fill, point, prelude::*, px, size,
};
use std::{collections::VecDeque, time::Instant};

/// Pixels per minute.
const PPM: f32 = 2.0;
/// Minutes between ticks, and the snap when dragging.
const STEP: f32 = 5.0;
const DAY: f32 = 1440.0;
pub const HEIGHT: f32 = 84.0;

#[derive(Clone, Copy, PartialEq)]
pub enum RulerKind {
    /// A length of time from 0 up to `max` minutes.
    Duration { max: f32 },
    /// A time of day; wraps around midnight.
    Clock,
}

pub enum RulerEvent {
    Changed,
}

struct Drag {
    start_x: f32,
    start_value: f32,
    travelled: f32,
    samples: VecDeque<(Instant, f32)>,
}

pub struct Ruler {
    kind: RulerKind,
    /// Position in minutes. Unbounded for `Clock` while gliding; read it through `minutes`.
    value: f32,
    glide: Option<Tween>,
    drag: Option<Drag>,
    /// Set by the scroll wheel, which moves in single minutes.
    fine: bool,
    wheel: f32,
    last_minutes: u32,
}

impl EventEmitter<RulerEvent> for Ruler {}

impl Ruler {
    pub fn new(kind: RulerKind, minutes: u32) -> Self {
        Self {
            kind,
            value: minutes as f32,
            glide: None,
            drag: None,
            fine: minutes % STEP as u32 != 0,
            wheel: 0.0,
            last_minutes: minutes,
        }
    }

    fn step(&self) -> f32 {
        if self.fine { 1.0 } else { STEP }
    }

    fn snap(&self, value: f32) -> f32 {
        let step = self.step();
        let snapped = (value / step).round() * step;
        match self.kind {
            RulerKind::Duration { max } => snapped.clamp(step, max),
            RulerKind::Clock => snapped,
        }
    }

    /// The selected value in whole minutes.
    pub fn minutes(&self) -> u32 {
        let snapped = self.snap(self.value);
        match self.kind {
            RulerKind::Duration { .. } => snapped as u32,
            RulerKind::Clock => snapped.rem_euclid(DAY) as u32,
        }
    }

    fn glide_to(&mut self, target: f32, ms: f32, cx: &mut Context<Self>) {
        let mut tween = Tween::at(self.value);
        tween.to(target, ms);
        self.glide = Some(tween);
        cx.notify();
    }

    /// Jump or glide to a value chosen elsewhere (a preset, or opening an editor).
    pub fn set(&mut self, minutes: u32, animate: bool, cx: &mut Context<Self>) {
        self.fine = minutes % STEP as u32 != 0;
        self.drag = None;
        if animate {
            let mut target = minutes as f32;
            if self.kind == RulerKind::Clock {
                // Take the short way round the clock.
                let current = self.value.rem_euclid(DAY);
                let delta = (target - current + DAY * 1.5).rem_euclid(DAY) - DAY * 0.5;
                self.value = current;
                target = current + delta;
            }
            let distance = (target - self.value).abs();
            self.glide_to(target, (320.0 + distance * 0.9).min(720.0), cx);
        } else {
            self.glide = None;
            self.value = minutes as f32;
            self.last_minutes = minutes;
            cx.notify();
        }
    }

    fn clamp(&self, value: f32) -> f32 {
        match self.kind {
            RulerKind::Duration { max } => value.clamp(0.0, max),
            RulerKind::Clock => value,
        }
    }

    fn begin_drag(&mut self, x: f32, cx: &mut Context<Self>) {
        self.glide = None;
        self.drag = Some(Drag {
            start_x: x,
            start_value: self.value,
            travelled: 0.0,
            samples: VecDeque::from([(Instant::now(), x)]),
        });
        cx.notify();
    }

    fn drag_to(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.travelled = drag.travelled.max((x - drag.start_x).abs());
        let now = Instant::now();
        drag.samples.push_back((now, x));
        while drag.samples.len() > 2
            && drag.samples.front().is_some_and(|(t, _)| now.duration_since(*t).as_millis() > 90)
        {
            drag.samples.pop_front();
        }
        let value = drag.start_value - (x - drag.start_x) / PPM;
        if drag.travelled > 3.0 {
            self.fine = false;
        }
        self.value = self.clamp(value);
        self.changed(cx);
        cx.notify();
    }

    fn end_drag(&mut self, x: f32, center_x: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if drag.travelled <= 3.0 {
            // A click: bring that point under the indicator.
            self.fine = false;
            let target = self.snap(self.clamp(self.value + (x - center_x) / PPM));
            self.glide_to(target, 420.0, cx);
            return;
        }
        // A flick: carry on in the same direction and land on a tick.
        let velocity = match (drag.samples.front(), drag.samples.back()) {
            (Some((t0, x0)), Some((t1, x1))) => {
                let dt = t1.duration_since(*t0).as_secs_f32();
                let stale = t1.elapsed().as_millis() > 60;
                if dt > 0.008 && !stale { -(x1 - x0) / dt / PPM } else { 0.0 }
            }
            _ => 0.0,
        };
        let carry = velocity * 0.26;
        let target = self.snap(self.clamp(self.value + carry));
        let ms = (300.0 + carry.abs() * 2.2).min(1300.0);
        self.glide_to(target, ms, cx);
    }

    fn scroll(&mut self, lines: f32, cx: &mut Context<Self>) {
        // One wheel notch arrives as three lines at the default Windows setting.
        self.wheel += lines;
        let notches = (self.wheel / 3.0).trunc();
        if notches == 0.0 {
            return;
        }
        self.wheel -= notches * 3.0;
        self.fine = true;
        self.drag = None;
        let from = self.glide.map(|g| g.target()).unwrap_or(self.value).round();
        let target = self.snap(self.clamp(from + notches));
        self.glide_to(target, 140.0, cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let minutes = self.minutes();
        if minutes != self.last_minutes {
            self.last_minutes = minutes;
            cx.emit(RulerEvent::Changed);
        }
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(glide) = self.glide else {
            return;
        };
        self.value = glide.get();
        if glide.active() {
            window.request_animation_frame();
        } else {
            self.value = glide.target();
            if self.kind == RulerKind::Clock {
                self.value = self.value.rem_euclid(DAY);
            }
            self.glide = None;
        }
        self.changed(cx);
    }
}

fn hour_label(kind: RulerKind, minutes: i32) -> String {
    match kind {
        RulerKind::Duration { .. } => match minutes / 60 {
            0 => "0".into(),
            h => format!("{h}h"),
        },
        RulerKind::Clock => {
            let hour = (minutes / 60).rem_euclid(24);
            let h12 = if hour % 12 == 0 { 12 } else { hour % 12 };
            format!("{h12} {}", if hour < 12 { "AM" } else { "PM" })
        }
    }
}

fn paint(bounds: Bounds<Pixels>, value: f32, kind: RulerKind, active: bool, window: &mut Window, cx: &mut App) {
    let left = f32::from(bounds.left());
    let top = f32::from(bounds.top());
    let width = f32::from(bounds.size.width);
    let half = width / 2.0;
    let center = left + half;
    let baseline = top + HEIGHT - 12.0;

    let first = ((value - half / PPM) / STEP).floor() as i32;
    let last = ((value + half / PPM) / STEP).ceil() as i32;
    let font = window.text_style().font();

    for k in first..=last {
        let minutes = k as f32 * STEP;
        if let RulerKind::Duration { max } = kind {
            if minutes < 0.0 || minutes > max {
                continue;
            }
        }
        let x = center + (minutes - value) * PPM;
        let distance = ((x - center) / half).abs().min(1.0);
        let fade = (1.0 - distance * distance).max(0.0).powf(1.4);
        let (height, alpha) = if k % 12 == 0 {
            (22.0, 0.85)
        } else if k % 6 == 0 {
            (14.0, 0.45)
        } else {
            (8.0, 0.24)
        };
        let tick = Bounds::new(point(px(x - 0.75), px(baseline - height)), size(px(1.5), px(height)));
        window.paint_quad(fill(tick, theme::text().opacity(alpha * fade)).corner_radii(px(0.75)));

        if k % 12 == 0 {
            let label = hour_label(kind, k * STEP as i32);
            let run = TextRun {
                len: label.len(),
                font: font.clone(),
                color: theme::dim().opacity(fade),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(label.into(), px(11.0), &[run], None);
            let origin = point(px(x) - line.width / 2.0, px(top + 8.0));
            let _ = line.paint(origin, px(14.0), window, cx);
        }
    }

    // The indicator: a fixed accent line the ticks slide under.
    let grow = if active { 3.0 } else { 0.0 };
    let indicator = Bounds::new(
        point(px(center - 1.0), px(baseline - 34.0 - grow)),
        size(px(2.0), px(40.0 + grow)),
    );
    window.paint_quad(fill(indicator, theme::accent()).corner_radii(px(1.0)));
}

impl Render for Ruler {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance(window, cx);
        let entity = cx.entity();
        let (value, kind, active) = (self.value, self.kind, self.drag.is_some());

        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                paint(bounds, value, kind, active, window, cx);
                window.set_cursor_style(CursorStyle::ResizeLeftRight, &hitbox);
                let center_x = f32::from(bounds.center().x);

                window.on_mouse_event({
                    let (entity, hitbox) = (entity.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble
                            && event.button == MouseButton::Left
                            && hitbox.is_hovered(window)
                        {
                            entity.update(cx, |ruler, cx| ruler.begin_drag(f32::from(event.position.x), cx));
                        }
                    }
                });
                window.on_mouse_event({
                    let entity = entity.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            entity.update(cx, |ruler, cx| ruler.drag_to(f32::from(event.position.x), cx));
                        }
                    }
                });
                window.on_mouse_event({
                    let entity = entity.clone();
                    move |event: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            entity.update(cx, |ruler, cx| {
                                ruler.end_drag(f32::from(event.position.x), center_x, cx)
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let entity = entity.clone();
                    move |event: &ScrollWheelEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                            let lines = match event.delta {
                                ScrollDelta::Lines(delta) => delta.y,
                                ScrollDelta::Pixels(delta) => f32::from(delta.y) / 16.0,
                            };
                            entity.update(cx, |ruler, cx| ruler.scroll(lines, cx));
                        }
                    }
                });
            },
        )
        .w_full()
        .h(px(HEIGHT))
    }
}
