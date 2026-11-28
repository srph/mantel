//! Time formatting shared by the views.

use chrono::{Local, TimeZone, Timelike};

/// "7:30" and "AM".
pub fn clock(hour: u32, minute: u32) -> (String, &'static str) {
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    (
        format!("{h12}:{minute:02}"),
        if hour % 24 < 12 { "AM" } else { "PM" },
    )
}

pub fn clock_string(hour: u32, minute: u32) -> String {
    let (t, ap) = clock(hour, minute);
    format!("{t} {ap}")
}

/// Wall-clock time of a timestamp, e.g. "5:30 PM".
pub fn clock_at(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(t) => clock_string(t.hour(), t.minute()),
        None => String::new(),
    }
}

/// Countdown digits: "5:42:10" or "42:10".
pub fn hms(remaining_ms: i64) -> String {
    let s = (remaining_ms.max(0) + 999) / 1000;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Compact duration: "6h", "1h 30m", "25m".
pub fn words(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// Time left until a timestamp, rounded up to the minute: "2d 1h", "3h 12m", "42m", "1m".
pub fn until(target_ms: i64, now_ms: i64) -> String {
    let minutes = (((target_ms - now_ms).max(0) + 59_999) / 60_000).max(1);
    if minutes >= 1440 {
        let (d, h) = (minutes / 1440, minutes % 1440 / 60);
        return if h == 0 { format!("{d}d") } else { format!("{d}d {h}h") };
    }
    words(minutes)
}
