//! A one-line text field, used for labels. Typing goes through GPUI's input handler so IME works.

use crate::theme;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, GlobalElementId, KeyDownEvent, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ShapedLine, SharedString, Style,
    TextRun, UTF16Selection, UnderlineStyle, Window, div, fill, point, prelude::*, px, relative,
    size,
};
use std::ops::Range;

/// Labels stay short enough to fit on one line everywhere they show.
pub const MAX_CHARS: usize = 24;

pub enum FieldEvent {
    Changed,
}

pub struct Field {
    focus: FocusHandle,
    /// Where focus goes on Enter or Escape.
    back: FocusHandle,
    text: String,
    placeholder: SharedString,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    layout: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    selecting: bool,
}

impl EventEmitter<FieldEvent> for Field {}

impl Field {
    pub fn new(placeholder: &'static str, back: FocusHandle, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            back,
            text: String::new(),
            placeholder: placeholder.into(),
            selected: 0..0,
            reversed: false,
            marked: None,
            layout: None,
            bounds: None,
            selecting: false,
        }
    }

    pub fn text(&self) -> &str {
        self.text.trim()
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_string();
        self.selected = self.text.len()..self.text.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        cx.notify();
    }

    fn previous(&self, offset: usize) -> usize {
        self.text[..offset].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next(&self, offset: usize) -> usize {
        self.text[offset..].chars().next().map_or(offset, |c| offset + c.len_utf8())
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        match (&self.bounds, &self.layout) {
            (Some(bounds), Some(line)) if !self.text.is_empty() => {
                line.closest_index_for_x(position.x - bounds.left()).min(self.text.len())
            }
            _ => 0,
        }
    }

    fn to_utf16(&self, offset: usize) -> usize {
        self.text[..offset.min(self.text.len())].encode_utf16().count()
    }

    fn from_utf16(&self, offset: usize) -> usize {
        let mut count = 0;
        for (i, c) in self.text.char_indices() {
            if count >= offset {
                return i;
            }
            count += c.len_utf16();
        }
        self.text.len()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.from_utf16(range.start)..self.from_utf16(range.end)
    }

    /// Put `new` in place of `range`, cut to fit the length limit. Returns where it ends.
    fn splice(&mut self, range: Range<usize>, new: &str) -> usize {
        let room = MAX_CHARS.saturating_sub(self.text.chars().count() - self.text[range.clone()].chars().count());
        let new: String = new.chars().filter(|c| !c.is_control()).take(room).collect();
        self.text.replace_range(range.clone(), &new);
        range.start + new.len()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let shift = keys.modifiers.shift;
        let ctrl = keys.modifiers.control;
        match keys.key.as_str() {
            "enter" | "escape" => window.focus(&self.back),
            "backspace" | "delete" => {
                if self.selected.is_empty() {
                    let to = if keys.key == "backspace" {
                        self.previous(self.cursor())
                    } else {
                        self.next(self.cursor())
                    };
                    self.select_to(to, cx);
                }
                self.replace_text_in_range(None, "", window, cx);
            }
            "left" | "right" | "home" | "end" => {
                let to = match keys.key.as_str() {
                    "home" => 0,
                    "end" => self.text.len(),
                    "left" if !shift && !self.selected.is_empty() => self.selected.start,
                    "right" if !shift && !self.selected.is_empty() => self.selected.end,
                    "left" => self.previous(self.cursor()),
                    _ => self.next(self.cursor()),
                };
                if shift { self.select_to(to, cx) } else { self.move_to(to, cx) }
            }
            "a" if ctrl => {
                self.move_to(0, cx);
                self.select_to(self.text.len(), cx);
            }
            "c" | "x" if ctrl => {
                if !self.selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[self.selected.clone()].to_string()));
                    if keys.key == "x" {
                        self.replace_text_in_range(None, "", window, cx);
                    }
                }
            }
            "v" if ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace_text_in_range(None, &text.replace(['\r', '\n'], " "), window, cx);
                }
            }
            // Everything else, typing included, is left for the input handler.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the window from taking focus back.
        cx.stop_propagation();
        window.focus(&self.focus);
        let at = self.index_at(event.position);
        if event.click_count >= 2 {
            self.move_to(0, cx);
            self.select_to(self.text.len(), cx);
            return;
        }
        self.selecting = true;
        if event.modifiers.shift { self.select_to(at, cx) } else { self.move_to(at, cx) }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            self.select_to(self.index_at(event.position), cx);
        }
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.range_from_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        let end = self.splice(range, new);
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        new_selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|r| self.range_from_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone());
        let start = range.start;
        let end = self.splice(range, new);
        self.marked = (end > start).then_some(start..end);
        self.selected = new_selected
            .map(|r| {
                // Offsets within the marked text, converted from UTF-16.
                let marked = &self.text[start..end];
                let at = |o: usize| {
                    let mut count = 0;
                    for (i, c) in marked.char_indices() {
                        if count >= o {
                            return start + i;
                        }
                        count += c.len_utf16();
                    }
                    end
                };
                at(r.start)..at(r.end)
            })
            .unwrap_or(end..end);
        self.reversed = false;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.layout.as_ref()?;
        let range = self.range_from_utf16(&range);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(range.start), bounds.top()),
            point(bounds.left() + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let bounds = self.bounds?;
        let index = self.layout.as_ref()?.index_for_x(at.x - bounds.left())?;
        Some(self.to_utf16(index))
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        div()
            .id("field")
            .track_focus(&self.focus)
            .w_full()
            .h(px(34.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded_full()
            .bg(if focused { theme::raised() } else { theme::surface() })
            .text_size(px(12.5))
            .text_color(theme::text())
            .cursor(CursorStyle::IBeam)
            .when(!focused, |d| d.hover(|s| s.bg(theme::raised())))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.selecting = false))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .child(Line { field: cx.entity() })
    }
}

/// Draws the text, selection and caret, and registers the input handler.
struct Line {
    field: Entity<Field>,
}

struct Painted {
    line: ShapedLine,
    selection: Option<Bounds<Pixels>>,
    caret: Option<Bounds<Pixels>>,
}

impl IntoElement for Line {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Painted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Painted {
        let field = self.field.read(cx);
        let style = window.text_style();
        let (text, color): (SharedString, _) = if field.text.is_empty() {
            (field.placeholder.clone(), theme::faint())
        } else {
            (field.text.clone().into(), style.color)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = match &field.marked {
            Some(marked) => [
                TextRun { len: marked.start, ..run.clone() },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun { len: text.len() - marked.end, ..run },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect(),
            None => vec![run],
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text, font_size, &runs, None);

        let x = |offset: usize| bounds.left() + line.x_for_index(offset);
        let (selection, caret) = if field.selected.is_empty() {
            let at = if field.text.is_empty() { bounds.left() } else { x(field.cursor()) };
            (None, Some(Bounds::new(point(at, bounds.top()), size(px(1.5), bounds.size.height))))
        } else {
            let range = &field.selected;
            (
                Some(Bounds::from_corners(
                    point(x(range.start), bounds.top()),
                    point(x(range.end), bounds.bottom()),
                )),
                None,
            )
        };
        Painted { line, selection, caret }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        painted: &mut Painted,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.field.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.field.clone()), cx);
        if let Some(selection) = painted.selection {
            window.paint_quad(fill(selection, theme::accent().opacity(0.3)));
        }
        let _ = painted.line.paint(bounds.origin, window.line_height(), window, cx);
        if focus.is_focused(window) {
            if let Some(caret) = painted.caret {
                window.paint_quad(fill(caret, theme::accent()));
            }
        }
        let line = painted.line.clone();
        self.field.update(cx, |field, _| {
            field.layout = Some(line);
            field.bounds = Some(bounds);
        });
    }
}
