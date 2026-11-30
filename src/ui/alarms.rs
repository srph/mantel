//! The alarms tab: a list with switches, and an editor built around the same ruler as the timer.

use super::{
    EDGE, enter,
    field::Field,
    icon, icon_button, pill,
    sounds::{self, PickerEvent, SoundPicker},
    ruler::{Ruler, RulerEvent, RulerKind},
};
use crate::{
    engine::{Engine, next_occurrence, now_ms},
    fmt,
    state::Alarm,
    theme::{self, Tween},
};
use chrono::{Local, Timelike};
use gpui::{Context, Div, Entity, FocusHandle, FontWeight, Subscription, Window, div, prelude::*, px, relative};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const SNOOZE: &[u32] = &[5, 10, 15, 30];
const REMIND: &[u32] = &[0, 5, 10, 15, 30];
const DAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const SEGMENT: f32 = 44.0;

fn index_of(options: &[u32], value: u32) -> f32 {
    options.iter().position(|o| *o == value).unwrap_or(0) as f32
}

fn repeat_summary(alarm: &Alarm) -> String {
    let d = alarm.days;
    match (d.iter().filter(|on| **on).count(), d[5], d[6]) {
        (0, _, _) => String::new(),
        (7, _, _) => "Every day".into(),
        (5, false, false) => "Weekdays".into(),
        (2, true, true) => "Weekends".into(),
        _ => DAY_NAMES
            .iter()
            .zip(d)
            .filter_map(|(name, on)| on.then_some(*name))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A switch, drawn at `t` between off (0) and on (1).
fn switch(t: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .w(px(46.0))
        .h(px(28.0))
        .rounded_full()
        .bg(theme::mix(theme::raised(), theme::accent(), t))
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(3.0 + 18.0 * t))
                .size(px(22.0))
                .rounded_full()
                .bg(gpui::white()),
        )
}

pub struct AlarmsView {
    engine: Entity<Engine>,
    ruler: Entity<Ruler>,
    draft: Option<Alarm>,
    switches: HashMap<u64, Tween>,
    snooze_x: Tween,
    remind_x: Tween,
    delete_armed: Option<Instant>,
    /// The sound list, while it is open over the editor.
    picker: Option<(Entity<SoundPicker>, Subscription)>,
    label: Entity<Field>,
    _subs: [Subscription; 2],
}

impl AlarmsView {
    pub fn new(engine: Entity<Engine>, back: FocusHandle, cx: &mut Context<Self>) -> Self {
        let ruler = cx.new(|_| Ruler::new(RulerKind::Clock, 7 * 60));
        let label = cx.new(|cx| Field::new("None", back, cx));
        let subs = [
            cx.observe(&engine, |_, _, cx| cx.notify()),
            cx.subscribe(&ruler, |this: &mut Self, ruler, _: &RulerEvent, cx| {
                let minutes = ruler.read(cx).minutes();
                if let Some(draft) = this.draft.as_mut() {
                    draft.hour = minutes / 60;
                    draft.minute = minutes % 60;
                    cx.notify();
                }
            }),
        ];
        Self {
            engine,
            ruler,
            draft: None,
            switches: HashMap::new(),
            snooze_x: Tween::at(0.0),
            remind_x: Tween::at(0.0),
            delete_armed: None,
            picker: None,
            label,
            _subs: subs,
        }
    }

    fn edit(&mut self, alarm: Option<Alarm>, cx: &mut Context<Self>) {
        let alarm = alarm.unwrap_or_else(|| {
            // Default to the next whole hour.
            let state = &self.engine.read(cx).state;
            Alarm {
                id: 0,
                hour: (Local::now().hour() + 1) % 24,
                minute: 0,
                days: [false; 7],
                enabled: true,
                snooze_min: state.snooze_min,
                remind_min: state.remind_min,
                snoozed_until_ms: None,
                sound: state.alarm_sound,
                label: String::new(),
            }
        });
        self.ruler.update(cx, |ruler, cx| ruler.set(alarm.minutes(), false, cx));
        self.label.update(cx, |field, cx| field.set_text(&alarm.label, cx));
        self.snooze_x.set(index_of(SNOOZE, alarm.snooze_min));
        self.remind_x.set(index_of(REMIND, alarm.remind_min));
        self.delete_armed = None;
        self.picker = None;
        self.draft = Some(alarm);
        cx.notify();
    }

    /// Leave the editor without saving. Returns false if it wasn't open.
    pub fn cancel_edit(&mut self, cx: &mut Context<Self>) -> bool {
        // Leaves the sound list first, then the editor.
        let was_open = self.picker.take().is_some() || self.draft.take().is_some();
        if was_open {
            cx.notify();
        }
        was_open
    }

    fn open_picker(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.draft.as_ref().map(|draft| draft.sound) else {
            return;
        };
        let picker = cx.new(|_| SoundPicker::new(current));
        let sub = cx.subscribe(&picker, |this: &mut Self, _, event: &PickerEvent, cx| {
            match *event {
                PickerEvent::Picked(sound) => {
                    if let Some(draft) = this.draft.as_mut() {
                        draft.sound = sound;
                    }
                }
                PickerEvent::Close => this.picker = None,
            }
            cx.notify();
        });
        self.picker = Some((picker, sub));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(mut alarm) = self.draft.take() {
            let minutes = self.ruler.read(cx).minutes();
            alarm.hour = minutes / 60;
            alarm.minute = minutes % 60;
            alarm.label = self.label.read(cx).text().to_string();
            self.engine.update(cx, |engine, cx| engine.save_alarm(alarm, cx));
        }
        cx.notify();
    }

    fn press_delete(&mut self, id: u64, cx: &mut Context<Self>) {
        match self.delete_armed {
            Some(at) if at.elapsed() < Duration::from_millis(350) => {}
            Some(_) => {
                self.draft = None;
                self.delete_armed = None;
                self.engine.update(cx, |engine, cx| engine.delete_alarm(id, cx));
            }
            None => {
                let at = Instant::now();
                self.delete_armed = Some(at);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_secs(4)).await;
                    let _ = this.update(cx, |this, cx| {
                        if this.delete_armed == Some(at) {
                            this.delete_armed = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    // ── List ─────────────────────────────────────────────────────────────────

    fn row(&mut self, alarm: &Alarm, now: i64, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let target = if alarm.enabled { 1.0 } else { 0.0 };
        let tween = self.switches.entry(alarm.id).or_insert_with(|| Tween::at(target));
        if tween.target() != target {
            tween.spring_to(target, 360.0);
        }
        if tween.active() {
            window.request_animation_frame();
        }
        let t = tween.get();

        let (time, meridiem) = fmt::clock(alarm.hour, alarm.minute);
        let (status, next) = match alarm.snoozed_until_ms {
            Some(until) => (format!("Snoozed to {}", fmt::clock_at(until)), String::new()),
            None => (
                repeat_summary(alarm),
                next_occurrence(alarm, now)
                    .filter(|_| alarm.enabled)
                    .map(|at| format!("In {}", fmt::until(at, now)))
                    .unwrap_or_default(),
            ),
        };
        // The label gives way first, so the schedule always fits.
        let label = alarm.label.clone();
        let schedule = [status, next]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{00B7} ");
        let (id, enabled, for_edit) = (alarm.id, alarm.enabled, alarm.clone());

        div()
            .id(("alarm", id))
            .flex()
            .items_center()
            .pl(px(EDGE))
            // The switch's hit area reaches 6px past it.
            .pr(px(EDGE - 6.0))
            .py(px(13.0))
            .border_b_1()
            .border_color(theme::line())
            .cursor_pointer()
            .hover(|s| s.bg(gpui::white().opacity(0.025)))
            .on_click(cx.listener(move |this, _, _, cx| this.edit(Some(for_edit.clone()), cx)))
            .child(
                div()
                    .flex_1()
                    .opacity(0.42 + 0.58 * t.clamp(0.0, 1.0))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .child(
                                div()
                                    .text_size(px(42.0))
                                    .line_height(relative(1.1))
                                    .font_weight(FontWeight::LIGHT)
                                    .child(time),
                            )
                            .child(
                                div()
                                    .ml(px(5.0))
                                    .mb(px(7.0))
                                    .text_size(px(15.0))
                                    .text_color(theme::dim())
                                    .child(meridiem),
                            ),
                    )
                    .when(!label.is_empty() || !schedule.is_empty(), |el| {
                        let both = !label.is_empty() && !schedule.is_empty();
                        el.child(
                            div()
                                .flex()
                                .text_size(px(12.5))
                                .text_color(theme::dim())
                                .when(!label.is_empty(), |el| el.child(div().min_w_0().truncate().child(label)))
                                .when(both, |el| el.child(div().flex_none().px(px(4.0)).child("\u{00B7}")))
                                .when(!schedule.is_empty(), |el| {
                                    el.child(div().flex_none().whitespace_nowrap().child(schedule))
                                }),
                        )
                    }),
            )
            .child(
                div()
                    .id(("switch", id))
                    .p(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.engine
                            .update(cx, |engine, cx| engine.set_alarm_enabled(id, !enabled, cx));
                    }))
                    .child(switch(t)),
            )
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let now = now_ms();
        let (alarms, next) = {
            let engine = self.engine.read(cx);
            (engine.state.alarms.clone(), engine.next_alarm_ms(now))
        };
        self.switches.retain(|id, _| alarms.iter().any(|a| a.id == *id));

        let summary = match next {
            Some(at) => format!("Next in {}", fmt::until(at, now)),
            None if alarms.is_empty() => String::new(),
            None => "All off".into(),
        };
        let header = div()
            .h(px(40.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(px(EDGE))
            .child(div().text_size(px(13.0)).text_color(theme::dim()).child(summary))
            .child(
                icon_button("add", "plus")
                    .bg(theme::surface())
                    .on_click(cx.listener(|this, _, _, cx| this.edit(None, cx))),
            );

        let body = if alarms.is_empty() {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .pb(px(40.0))
                .child(icon("bell", 26.0, theme::faint()))
                .child(div().text_size(px(13.0)).text_color(theme::dim()).child("No alarms"))
                .into_any_element()
        } else {
            let rows: Vec<_> = alarms.iter().map(|alarm| self.row(alarm, now, window, cx)).collect();
            div()
                .id("alarm-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .border_t_1()
                .border_color(theme::line())
                .mt(px(8.0))
                .children(rows)
                .into_any_element()
        };

        div().size_full().flex().flex_col().child(header).child(body)
    }

    // ── Editor ───────────────────────────────────────────────────────────────

    fn segmented(
        &self,
        id: &'static str,
        options: &'static [u32],
        selected: u32,
        x: f32,
        cx: &mut Context<Self>,
        pick: fn(&mut Self, u32),
    ) -> Div {
        let items = options.iter().map(|value| {
            let value = *value;
            div()
                .id((id, value))
                .w(px(SEGMENT))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if value == selected { theme::text() } else { theme::dim() })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    pick(this, value);
                    cx.notify();
                }))
                .child(if value == 0 { "Off".to_string() } else { format!("{value}m") })
        });
        div()
            .relative()
            .flex()
            .h(px(34.0))
            .p(px(3.0))
            .rounded_full()
            .bg(theme::surface())
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0 + x * SEGMENT))
                    .w(px(SEGMENT))
                    .h(px(28.0))
                    .rounded_full()
                    .bg(theme::raised()),
            )
            .children(items.collect::<Vec<_>>())
    }

    fn editor(&mut self, draft: Alarm, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.snooze_x.active() || self.remind_x.active() {
            window.request_animation_frame();
        }
        let now = now_ms();
        let (time, meridiem) = fmt::clock(draft.hour, draft.minute);
        let rings_in = next_occurrence(&draft, now)
            .map(|at| format!("In {}", fmt::until(at, now)))
            .unwrap_or_default();
        let armed = self.delete_armed.is_some();
        let id = draft.id;

        let delete = if id == 0 {
            div().into_any_element()
        } else if armed {
            div()
                .id("delete-confirm")
                .h(px(32.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(theme::danger())
                .text_color(gpui::white())
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.press_delete(id, cx)))
                .child("Delete")
                .into_any_element()
        } else {
            icon_button("delete", "trash")
                .on_click(cx.listener(move |this, _, _, cx| this.press_delete(id, cx)))
                .into_any_element()
        };

        let day = |index: usize, cx: &mut Context<Self>| {
            let on = draft.days[index];
            div()
                .id(("day", index))
                .size(px(38.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .bg(if on { theme::accent() } else { theme::surface() })
                .text_color(if on { theme::on_accent() } else { theme::dim() })
                .cursor_pointer()
                .active(|s| s.opacity(0.7))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(draft) = this.draft.as_mut() {
                        draft.days[index] = !draft.days[index];
                        cx.notify();
                    }
                }))
                .child(DAYS[index])
        };

        let setting = |label: &'static str, control: Div| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(14.0)).child(label))
                .child(control)
        };
        let snooze = self.segmented("snooze", SNOOZE, draft.snooze_min, self.snooze_x.get(), cx, |this, value| {
            if let Some(draft) = this.draft.as_mut() {
                draft.snooze_min = value;
                this.snooze_x.to(index_of(SNOOZE, value), 300.0);
            }
        });
        let remind = self.segmented("remind", REMIND, draft.remind_min, self.remind_x.get(), cx, |this, value| {
            if let Some(draft) = this.draft.as_mut() {
                draft.remind_min = value;
                this.remind_x.to(index_of(REMIND, value), 300.0);
            }
        });
        let sound = div().child(
            sounds::chip("sound", draft.sound, false).on_click(cx.listener(|this, _, _, cx| this.open_picker(cx))),
        );

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(EDGE))
                    .child(icon_button("back", "back").on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_edit(cx);
                    })))
                    .child(delete),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(72.0))
                            .line_height(relative(1.0))
                            .font_weight(FontWeight::LIGHT)
                            .child(time),
                    )
                    .child(
                        div()
                            .ml(px(6.0))
                            .mb(px(11.0))
                            .text_size(px(22.0))
                            .text_color(theme::dim())
                            .child(meridiem),
                    ),
            )
            .child(
                div()
                    .mt(px(4.0))
                    .flex()
                    .justify_center()
                    .text_size(px(13.0))
                    .text_color(theme::dim())
                    .child(rings_in),
            )
            .child(div().mt(px(22.0)).w_full().child(self.ruler.clone()))
            .child(
                div()
                    .mt(px(22.0))
                    .px(px(EDGE))
                    .flex()
                    .justify_between()
                    .children((0..7).map(|i| day(i, cx)).collect::<Vec<_>>()),
            )
            .child(
                div()
                    .mt(px(22.0))
                    .px(px(EDGE))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(setting("Label", div().w(px(182.0)).child(self.label.clone())))
                    .child(setting("Snooze", snooze))
                    .child(setting("Reminder", remind))
                    .child(setting("Sound", sound)),
            )
            .child(div().flex_1())
            .child(
                div().w_full().flex().px(px(EDGE)).pb(px(EDGE)).child(
                    pill("save", "Save", theme::accent(), theme::on_accent())
                        .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                ),
            )
    }
}

impl Render for AlarmsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((picker, _)) = &self.picker {
            return enter("alarm-sound", picker.clone()).into_any_element();
        }
        match self.draft.clone() {
            Some(draft) => enter("alarm-editor", self.editor(draft, window, cx)).into_any_element(),
            None => enter("alarm-list", self.list(window, cx)).into_any_element(),
        }
    }
}
