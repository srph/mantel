//! Choosing a sound: a chip that shows the current one, and the list it opens.

use super::{icon, icon_button};
use crate::{sound, theme};
use gpui::{Context, Div, EventEmitter, FontWeight, Stateful, Window, div, prelude::*, px};
use std::time::Instant;

/// A small pill naming the current sound. Clicking it should open the picker.
pub fn chip(id: &'static str, current: u8, bell: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.0))
        .pl(px(if bell { 12.0 } else { 14.0 }))
        .pr(px(9.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .rounded_full()
        .bg(theme::surface())
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text())
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised()))
        .active(|s| s.opacity(0.75))
        .when(bell, |d| d.child(icon("bell", 14.0, theme::dim())))
        .child(sound::name(current))
        .child(icon("forward", 13.0, theme::faint()))
}

pub enum PickerEvent {
    Picked(u8),
    Close,
}

/// The list of sounds. Each row selects on click and has its own play button.
pub struct SoundPicker {
    selected: u8,
    /// The sound being previewed, and when it started.
    playing: Option<(u8, Instant)>,
}

impl EventEmitter<PickerEvent> for SoundPicker {}

impl SoundPicker {
    pub fn new(selected: u8) -> Self {
        Self { selected, playing: None }
    }

    fn pick(&mut self, id: u8, cx: &mut Context<Self>) {
        self.selected = id;
        cx.emit(PickerEvent::Picked(id));
        cx.notify();
    }

    fn toggle_preview(&mut self, id: u8, cx: &mut Context<Self>) {
        if self.playing.is_some_and(|(playing, _)| playing == id) {
            sound::stop_preview();
            self.playing = None;
        } else if sound::preview(id) {
            let started = Instant::now();
            self.playing = Some((id, started));
            let length = sound::duration(id);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(length).await;
                let _ = this.update(cx, |this, cx| {
                    if this.playing == Some((id, started)) {
                        this.playing = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn row(&self, id: u8, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.selected == id;
        let playing = self.playing.is_some_and(|(playing, _)| playing == id);
        div()
            .id(("sound", id as usize))
            .h(px(44.0))
            .flex()
            .flex_none()
            .items_center()
            .pl(px(24.0))
            .pr(px(16.0))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::white().opacity(0.025)))
            .on_click(cx.listener(move |this, _, _, cx| this.pick(id, cx)))
            .child(
                div()
                    .w(px(28.0))
                    .flex_none()
                    .when(selected, |d| d.child(icon("check", 16.0, theme::accent()))),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.0))
                    .text_color(if selected { theme::text() } else { theme::dim() })
                    .child(sound::name(id)),
            )
            .child(
                div()
                    .id(("preview", id as usize))
                    .size(px(32.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .when(playing, |d| d.bg(theme::raised()))
                    .hover(|s| s.bg(theme::raised()))
                    .active(|s| s.opacity(0.7))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_preview(id, cx);
                    }))
                    .child(if playing {
                        icon("stop", 14.0, theme::text())
                    } else {
                        icon("play", 14.0, theme::dim())
                    }),
            )
    }
}

impl Drop for SoundPicker {
    fn drop(&mut self) {
        if self.playing.is_some() {
            sound::stop_preview();
        }
    }
}

impl Render for SoundPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = sound::available().into_iter().map(|id| self.row(id, cx)).collect();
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
                    .gap(px(6.0))
                    .px(px(14.0))
                    .child(icon_button("sounds-back", "back").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(PickerEvent::Close);
                    })))
                    .child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).child("Sound")),
            )
            .child(
                div()
                    .id("sound-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .mt(px(8.0))
                    .pb(px(12.0))
                    .children(rows),
            )
    }
}
