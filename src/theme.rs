//! Colours, type and motion shared by every view.

use gpui::{Hsla, rgb};
use std::time::Instant;

pub const FONT: &str = "Segoe UI Variable Display";

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn bg() -> Hsla {
    c(0x0C0C0E)
}
pub fn surface() -> Hsla {
    c(0x161619)
}
pub fn raised() -> Hsla {
    c(0x222226)
}
pub fn line() -> Hsla {
    c(0xFFFFFF).opacity(0.06)
}
pub fn text() -> Hsla {
    c(0xF3F3F4)
}
pub fn dim() -> Hsla {
    c(0x8C8C95)
}
pub fn faint() -> Hsla {
    c(0x4B4B53)
}
pub fn accent() -> Hsla {
    c(0xFF9F0A)
}
/// The timer ring while more than a quarter is left.
pub fn blue() -> Hsla {
    c(0x0A84FF)
}
pub fn danger() -> Hsla {
    c(0xFF453A)
}
pub fn on_accent() -> Hsla {
    c(0x1A1000)
}

pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (gpui::Rgba, gpui::Rgba) = (a.into(), b.into());
    let t = t.clamp(0.0, 1.0);
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

/// Ease-out with a slight overshoot, for things that should feel springy.
pub fn ease_spring(t: f32) -> f32 {
    let s = 1.4;
    let u = t - 1.0;
    1.0 + (s + 1.0) * u * u * u + s * u * u
}

/// A value that glides to its target. Read it every frame while `active`.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    ms: f32,
    spring: bool,
}

impl Tween {
    pub fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            ms: 0.0,
            spring: false,
        }
    }

    pub fn to(&mut self, value: f32, ms: f32) {
        self.from = self.get();
        self.to = value;
        self.start = Instant::now();
        self.ms = ms;
        self.spring = false;
    }

    pub fn spring_to(&mut self, value: f32, ms: f32) {
        self.to(value, ms);
        self.spring = true;
    }

    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    fn progress(&self) -> f32 {
        if self.ms <= 0.0 {
            1.0
        } else {
            (self.start.elapsed().as_secs_f32() * 1000.0 / self.ms).min(1.0)
        }
    }

    pub fn get(&self) -> f32 {
        let t = self.progress();
        let eased = if self.spring { ease_spring(t) } else { ease_out(t) };
        self.from + (self.to - self.from) * eased
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn active(&self) -> bool {
        self.progress() < 1.0
    }
}
