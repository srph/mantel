//! Persisted data: timer, alarms and window placement, stored as JSON in %APPDATA%\Mantel.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, path::PathBuf, thread, time::Duration};

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Mantel");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Write to a temp file, then rename over the target so a crash can't leave a half-written file.
pub fn write_atomic(name: &str, contents: &str) {
    let dir = data_dir();
    let target = dir.join(name);
    let tmp = dir.join(format!("{name}.tmp"));
    if fs::write(&tmp, contents).is_err() {
        return;
    }
    // The widget may have the file open for a moment; retry before falling back.
    for _ in 0..4 {
        if fs::rename(&tmp, &target).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(12));
    }
    let _ = fs::write(&target, contents);
    let _ = fs::remove_file(&tmp);
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    fs::read_to_string(data_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(name: &str, value: &T) {
    if let Ok(json) = serde_json::to_string_pretty(value) {
        write_atomic(name, &json);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Timer {
    #[default]
    Idle,
    Running {
        end_ms: i64,
        total_ms: i64,
    },
    Paused {
        remaining_ms: i64,
        total_ms: i64,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Alarm {
    pub id: u64,
    pub hour: u32,
    pub minute: u32,
    /// Monday first. All false means the alarm fires once.
    pub days: [bool; 7],
    pub enabled: bool,
    pub snooze_min: u32,
    /// Heads-up this many minutes before the alarm. 0 is off.
    pub remind_min: u32,
    #[serde(default)]
    pub snoozed_until_ms: Option<i64>,
    /// Which sound rings. 0 is Mantel's own chime; see `sound`.
    #[serde(default)]
    pub sound: u8,
    /// Shown with the alarm. Empty is none.
    #[serde(default)]
    pub label: String,
}

impl Alarm {
    pub fn repeats(&self) -> bool {
        self.days.iter().any(|d| *d)
    }

    pub fn minutes(&self) -> u32 {
        self.hour * 60 + self.minute
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct State {
    pub timer: Timer,
    /// Last duration chosen on the ruler, in minutes.
    pub timer_minutes: u32,
    /// Label for the timer, kept for the next one like the duration. Empty is none.
    pub timer_label: String,
    pub alarms: Vec<Alarm>,
    pub next_id: u64,
    /// Defaults for new alarms; they follow the last values chosen.
    pub snooze_min: u32,
    pub remind_min: u32,
    pub alarm_sound: u8,
    pub timer_sound: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            timer: Timer::Idle,
            timer_minutes: 360,
            timer_label: String::new(),
            alarms: Vec::new(),
            next_id: 1,
            snooze_min: 10,
            remind_min: 0,
            alarm_sound: 0,
            timer_sound: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    #[default]
    Timer,
    Alarms,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct WindowState {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    /// Exact outer frame in physical pixels, used to restore the window to the pixel.
    pub frame: Option<[i32; 4]>,
    pub tab: Tab,
}

pub const STATE_FILE: &str = "state.json";
pub const WINDOW_FILE: &str = "window.json";
pub const WIDGET_FILE: &str = "widget.json";
