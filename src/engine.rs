//! Timer and alarm logic. Owns the state, decides when things ring, and feeds the widget file.

use crate::{
    sound,
    state::{self, Alarm, State, Timer},
};
use chrono::{Datelike, Days, Local, TimeZone};
use gpui::{Context, EventEmitter, Task};
use serde_json::json;
use std::{
    collections::VecDeque,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// How late an alarm or timer may fire after its due time (e.g. after waking from sleep).
const GRACE_MS: i64 = 10 * 60_000;
/// The chime stops by itself after this long; the ring window stays up.
const RING_SOUND_MS: i64 = 5 * 60_000;
const MIN_MS: i64 = 60_000;
/// How far ahead the widget file lists alarms.
const WIDGET_DAYS: i64 = 8;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// First time the alarm fires strictly after `after_ms`.
pub fn next_occurrence(alarm: &Alarm, after_ms: i64) -> Option<i64> {
    let after = Local.timestamp_millis_opt(after_ms).single()?;
    let repeats = alarm.repeats();
    for offset in 0..8 {
        let date = after.date_naive().checked_add_days(Days::new(offset))?;
        if repeats && !alarm.days[date.weekday().num_days_from_monday() as usize] {
            continue;
        }
        let naive = date.and_hms_opt(alarm.hour, alarm.minute, 0)?;
        if let Some(at) = Local.from_local_datetime(&naive).earliest() {
            let ms = at.timestamp_millis();
            if ms > after_ms {
                return Some(ms);
            }
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ring {
    Timer {
        total_ms: i64,
        label: String,
    },
    Alarm {
        id: u64,
        hour: u32,
        minute: u32,
        snooze_min: u32,
        sound: u8,
        label: String,
    },
}

pub enum EngineEvent {
    /// The front of the ring queue changed (something started or stopped ringing).
    RingChanged,
    Reminder {
        hour: u32,
        minute: u32,
        minutes: u32,
        label: String,
    },
}

pub struct Engine {
    pub state: State,
    pub ringing: VecDeque<Ring>,
    ring_since_ms: i64,
    sound_on: bool,
    last_check_ms: i64,
    last_minute: i64,
    _tick: Task<()>,
}

impl EventEmitter<EngineEvent> for Engine {}

impl Engine {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut state: State = state::load(state::STATE_FILE);
        let now = now_ms();

        // A timer that ran out long ago while the app was closed is not worth ringing for.
        if let Timer::Running { end_ms, .. } = state.timer {
            if now - end_ms > GRACE_MS {
                state.timer = Timer::Idle;
            }
        }
        for alarm in &mut state.alarms {
            if alarm.snoozed_until_ms.is_some_and(|t| now - t > GRACE_MS) {
                alarm.snoozed_until_ms = None;
            }
        }

        let tick = cx.spawn(async move |this, cx| {
            loop {
                let wait = match this.read_with(cx, |engine, _| engine.next_wake()) {
                    Ok(wait) => wait,
                    Err(_) => break,
                };
                cx.background_executor().timer(wait).await;
                if this.update(cx, |engine, cx| engine.tick(cx)).is_err() {
                    break;
                }
            }
        });

        let engine = Self {
            state,
            ringing: VecDeque::new(),
            ring_since_ms: 0,
            sound_on: false,
            last_check_ms: now,
            last_minute: now / MIN_MS,
            _tick: tick,
        };
        engine.persist();
        engine
    }

    /// Sleep until the countdown's next visible change, or half a second when nothing is running.
    fn next_wake(&self) -> Duration {
        let ms = match self.state.timer {
            Timer::Running { end_ms, .. } => ((end_ms - now_ms()).rem_euclid(1000) + 4).clamp(10, 1000),
            _ => 500,
        };
        Duration::from_millis(ms as u64)
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let prev = self.last_check_ms.min(now);
        self.last_check_ms = now;
        let mut changed = false;
        let mut rings = Vec::new();

        if let Timer::Running { end_ms, total_ms } = self.state.timer {
            if now >= end_ms {
                self.state.timer = Timer::Idle;
                changed = true;
                if now - end_ms <= GRACE_MS {
                    rings.push(Ring::Timer {
                        total_ms,
                        label: self.state.timer_label.clone(),
                    });
                }
            }
        }

        for alarm in &mut self.state.alarms {
            if !alarm.enabled {
                continue;
            }
            let ring = Ring::Alarm {
                id: alarm.id,
                hour: alarm.hour,
                minute: alarm.minute,
                snooze_min: alarm.snooze_min,
                sound: alarm.sound,
                label: alarm.label.clone(),
            };
            if let Some(until) = alarm.snoozed_until_ms {
                if until <= now {
                    alarm.snoozed_until_ms = None;
                    changed = true;
                    if !alarm.repeats() {
                        // A one-off alarm was only kept on for its snooze.
                        alarm.enabled = false;
                    }
                    if now - until <= GRACE_MS {
                        rings.push(ring.clone());
                    }
                }
            }
            let Some(due) = next_occurrence(alarm, prev) else {
                continue;
            };
            if due <= now {
                changed = true;
                if !alarm.repeats() {
                    alarm.enabled = false;
                }
                if now - due <= GRACE_MS && !rings.contains(&ring) {
                    rings.push(ring);
                }
            } else if alarm.remind_min > 0 {
                let remind_at = due - alarm.remind_min as i64 * MIN_MS;
                if remind_at > prev && remind_at <= now {
                    cx.emit(EngineEvent::Reminder {
                        hour: alarm.hour,
                        minute: alarm.minute,
                        minutes: ((due - now + MIN_MS - 1) / MIN_MS) as u32,
                        label: alarm.label.clone(),
                    });
                }
            }
        }

        for ring in rings {
            if !self.ringing.contains(&ring) {
                self.ringing.push_back(ring);
                changed = true;
            }
        }

        if self.sound_on && now - self.ring_since_ms > RING_SOUND_MS {
            sound::stop();
            self.sound_on = false;
        }

        let minute = now / MIN_MS;
        if changed {
            self.commit(cx);
        } else if matches!(self.state.timer, Timer::Running { .. }) || minute != self.last_minute {
            cx.notify();
        }
        self.last_minute = minute;
    }

    /// Save, refresh the widget, keep sound in step with the ring queue, and redraw.
    fn commit(&mut self, cx: &mut Context<Self>) {
        self.sync_ring(cx);
        self.persist();
        cx.notify();
    }

    fn sync_ring(&mut self, cx: &mut Context<Self>) {
        let should_ring = !self.ringing.is_empty();
        if should_ring && !self.sound_on && self.ring_since_ms == 0 {
            self.ring_since_ms = now_ms();
            self.sound_on = true;
            sound::start_alarm(self.ring_sound());
        } else if !should_ring && self.ring_since_ms != 0 {
            sound::stop();
            self.sound_on = false;
            self.ring_since_ms = 0;
        }
        cx.emit(EngineEvent::RingChanged);
    }

    /// The sound for whatever is at the front of the ring queue.
    fn ring_sound(&self) -> u8 {
        match self.ringing.front() {
            Some(Ring::Alarm { sound, .. }) => *sound,
            _ => self.state.timer_sound,
        }
    }

    fn persist(&self) {
        state::save(state::STATE_FILE, &self.state);
        state::write_atomic(state::WIDGET_FILE, &self.widget_json());
    }

    /// The small file the Rainmeter skin reads. Times are whole epoch seconds.
    fn widget_json(&self) -> String {
        let now = now_ms();
        let mut json = match self.ringing.front() {
            Some(Ring::Timer { label, .. }) => json!({ "mode": "ringing", "text": "0:00", "label": label }),
            Some(Ring::Alarm { hour, minute, label, .. }) => json!({
                "mode": "ringing",
                "text": crate::fmt::clock_string(*hour, *minute),
                "label": label,
            }),
            None => match self.state.timer {
                Timer::Running { end_ms, total_ms } => json!({
                    "mode": "timer",
                    "end": end_ms / 1000,
                    "total": total_ms / 1000,
                    "label": self.state.timer_label,
                }),
                Timer::Paused { remaining_ms, total_ms } => json!({
                    "mode": "paused",
                    "remaining": (remaining_ms + 999) / 1000,
                    "total": total_ms / 1000,
                    "label": self.state.timer_label,
                }),
                Timer::Idle => {
                    let alarms = self.upcoming_alarms(now);
                    if alarms.is_empty() {
                        json!({ "mode": "idle" })
                    } else {
                        let alarms: Vec<_> = alarms.iter().map(|(at, label)| json!([at / 1000, label])).collect();
                        json!({ "mode": "alarm", "alarms": alarms })
                    }
                }
            },
        };
        // Leave out an empty label.
        if json["label"] == "" {
            if let Some(map) = json.as_object_mut() {
                map.remove("label");
            }
        }
        json.to_string()
    }

    /// Every time an enabled alarm rings in the coming week, soonest first. The widget steps
    /// through these itself, so it still shows the next alarm when the file goes stale.
    fn upcoming_alarms(&self, now: i64) -> Vec<(i64, &str)> {
        let horizon = now + WIDGET_DAYS * 24 * 60 * MIN_MS;
        let mut list = Vec::new();
        for alarm in self.state.alarms.iter().filter(|a| a.enabled) {
            let label = alarm.label.as_str();
            if let Some(until) = alarm.snoozed_until_ms {
                list.push((until, label));
                if !alarm.repeats() {
                    // A one-off alarm turns off once its snooze rings.
                    continue;
                }
            }
            let mut after = now;
            while let Some(at) = next_occurrence(alarm, after).filter(|&at| at <= horizon) {
                list.push((at, label));
                if !alarm.repeats() {
                    break;
                }
                after = at;
            }
        }
        list.sort_by_key(|(at, _)| *at);
        list
    }

    pub fn next_alarm_ms(&self, now: i64) -> Option<i64> {
        self.next_alarm(now).map(|(at, _)| at)
    }

    /// The enabled alarm that rings soonest, and when.
    fn next_alarm(&self, now: i64) -> Option<(i64, &Alarm)> {
        self.state
            .alarms
            .iter()
            .filter(|a| a.enabled)
            .filter_map(|a| match (a.snoozed_until_ms, next_occurrence(a, now)) {
                (Some(s), Some(n)) => Some((s.min(n), a)),
                (s, n) => s.or(n).map(|at| (at, a)),
            })
            .min_by_key(|(at, _)| *at)
    }

    // ── Timer ────────────────────────────────────────────────────────────────

    /// Remaining and total milliseconds, and whether the timer is paused.
    pub fn countdown(&self) -> Option<(i64, i64, bool)> {
        match self.state.timer {
            Timer::Idle => None,
            Timer::Running { end_ms, total_ms } => Some(((end_ms - now_ms()).max(0), total_ms, false)),
            Timer::Paused { remaining_ms, total_ms } => Some((remaining_ms, total_ms, true)),
        }
    }

    /// End times land on whole seconds so the app and the widget tick over together.
    fn end_from(remaining_ms: i64) -> i64 {
        (now_ms() + remaining_ms + 999) / 1000 * 1000
    }

    pub fn start_timer(&mut self, minutes: u32, cx: &mut Context<Self>) {
        let total_ms = minutes.max(1) as i64 * MIN_MS;
        self.state.timer_minutes = minutes.max(1);
        self.state.timer = Timer::Running {
            end_ms: Self::end_from(total_ms),
            total_ms,
        };
        self.commit(cx);
    }

    pub fn set_timer_minutes(&mut self, minutes: u32) {
        self.state.timer_minutes = minutes.max(1);
    }

    pub fn set_timer_label(&mut self, label: &str) {
        self.state.timer_label = label.trim().to_string();
    }

    pub fn set_timer_sound(&mut self, sound: u8, cx: &mut Context<Self>) {
        self.state.timer_sound = sound;
        self.persist();
        cx.notify();
    }

    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.state.timer = match self.state.timer {
            Timer::Running { end_ms, total_ms } => Timer::Paused {
                remaining_ms: (end_ms - now_ms()).max(1000),
                total_ms,
            },
            Timer::Paused { remaining_ms, total_ms } => Timer::Running {
                end_ms: Self::end_from(remaining_ms),
                total_ms,
            },
            Timer::Idle => return,
        };
        self.commit(cx);
    }

    pub fn stop_timer(&mut self, cx: &mut Context<Self>) {
        if self.state.timer != Timer::Idle {
            self.state.timer = Timer::Idle;
            self.commit(cx);
        }
    }

    /// Add or remove time while the timer is running or paused.
    pub fn add_minutes(&mut self, minutes: i64, cx: &mut Context<Self>) {
        let delta = minutes * MIN_MS;
        self.state.timer = match self.state.timer {
            Timer::Running { end_ms, total_ms } => {
                let remaining = (end_ms - now_ms() + delta).max(MIN_MS);
                Timer::Running {
                    end_ms: Self::end_from(remaining),
                    total_ms: (total_ms + delta).max(remaining),
                }
            }
            Timer::Paused { remaining_ms, total_ms } => {
                let remaining = (remaining_ms + delta).max(MIN_MS);
                Timer::Paused {
                    remaining_ms: remaining,
                    total_ms: (total_ms + delta).max(remaining),
                }
            }
            Timer::Idle => return,
        };
        self.commit(cx);
    }

    // ── Alarms ───────────────────────────────────────────────────────────────

    /// Insert a new alarm (id 0) or replace an existing one.
    pub fn save_alarm(&mut self, mut alarm: Alarm, cx: &mut Context<Self>) {
        alarm.snoozed_until_ms = None;
        alarm.enabled = true;
        alarm.label = alarm.label.trim().to_string();
        self.state.snooze_min = alarm.snooze_min;
        self.state.remind_min = alarm.remind_min;
        self.state.alarm_sound = alarm.sound;
        if alarm.id == 0 {
            alarm.id = self.state.next_id;
            self.state.next_id += 1;
            self.state.alarms.push(alarm);
        } else if let Some(slot) = self.state.alarms.iter_mut().find(|a| a.id == alarm.id) {
            *slot = alarm;
        }
        self.state.alarms.sort_by_key(|a| a.minutes());
        self.commit(cx);
    }

    pub fn delete_alarm(&mut self, id: u64, cx: &mut Context<Self>) {
        self.state.alarms.retain(|a| a.id != id);
        self.ringing.retain(|r| !matches!(r, Ring::Alarm { id: rid, .. } if *rid == id));
        self.commit(cx);
    }

    pub fn set_alarm_enabled(&mut self, id: u64, enabled: bool, cx: &mut Context<Self>) {
        if let Some(alarm) = self.state.alarms.iter_mut().find(|a| a.id == id) {
            alarm.enabled = enabled;
            alarm.snoozed_until_ms = None;
            self.commit(cx);
        }
    }

    // ── Ringing ──────────────────────────────────────────────────────────────

    fn pop_ring(&mut self, cx: &mut Context<Self>) -> Option<Ring> {
        let ring = self.ringing.pop_front();
        if !self.ringing.is_empty() {
            // Next in the queue starts fresh.
            self.ring_since_ms = 0;
            self.sound_on = false;
        }
        self.commit(cx);
        ring
    }

    pub fn stop_ring(&mut self, cx: &mut Context<Self>) {
        self.pop_ring(cx);
    }

    pub fn snooze_ring(&mut self, cx: &mut Context<Self>) {
        if let Some(Ring::Alarm { id, snooze_min, .. }) = self.ringing.front().cloned() {
            if let Some(alarm) = self.state.alarms.iter_mut().find(|a| a.id == id) {
                alarm.enabled = true;
                alarm.snoozed_until_ms = Some(now_ms() + snooze_min.max(1) as i64 * MIN_MS);
            }
        }
        self.pop_ring(cx);
    }
}
