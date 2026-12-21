//! Simple single-line text input widget with text selection.
//!
//! Click the field **or its label** to focus (clicking the label
//! changes neither the contents nor the cursor); clicking inside
//! the field places the cursor at the nearest grapheme-cluster
//! boundary, dragging selects, and double-clicking selects a word.
//! Shift+arrows and Shift+Home/End extend the selection,
//! Ctrl/Cmd+A selects all, typing/Backspace/Delete replace or
//! remove the selection as a whole, and plain arrows collapse it.
//! Enter/Escape release focus. Clipboard and IME are not
//! supported yet.

use crate::context::FoxGui;
use crate::draw::{DrawCommand, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::grapheme;
use crate::id::{split_label, Id};
use crate::input::{Key, MouseButton};
use crate::response::Response;
use crate::state::TextEditState;

/// Preferred field width before available space limits it.
const PREFERRED_FIELD_WIDTH: f32 = 200.0;
/// Seconds within which two field presses count as a double click.
const DOUBLE_CLICK_SECS: f32 = 0.4;

impl FoxGui {
    /// Shows a single-line text input bound to the application's `text`.
    ///
    /// [`Response::changed`] is set on the frame the contents change,
    /// and [`Response::has_selection`] reports a non-empty selection.
    ///
    /// # Panics
    ///
    /// Panics if another interactive widget with the same Id was
    /// already built this frame (see the [`crate::id`] module).
    /// The cursor and selection move by grapheme cluster (see the
    /// crate-internal segmentation module for the covered subset).
    pub fn text_input(&mut self, label: &str, text: &mut String) -> Response {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let spacing = self.style().item_spacing.x;
        let available = self.available_width();
        let field_width = PREFERRED_FIELD_WIDTH
            .min((available - text_size.x - spacing).max(60.0))
            .max(40.0);
        let size = Vec2::new(
            field_width + spacing + text_size.x,
            self.style().frame_height(),
        );
        let rect = self.allocate(size);
        let field = Rect::new(rect.min, Vec2::new(field_width, rect.height()));
        let id = self.make_id(label);
        self.register_interactive_id(id, label);

        // Clicking outside both the field and its label releases
        // focus. Clicking the label focuses via `interact` below
        // without changing text or cursor (S6).
        if self.input().is_mouse_pressed(MouseButton::Left)
            && !rect.contains(self.input().mouse_pos)
            && self.is_focused(id)
        {
            self.clear_focus();
        }

        let mut response = self.interact_keyboard(id, rect);
        if response.hovered() && field.contains(self.input().mouse_pos) {
            self.request_cursor(MouseCursor::Text);
        }
        if self.is_suppressed() {
            // Inside a collapsed window: no editing, no drawing
            // (drawing is suppressed in the context too).
            response.set_focused(false);
            return response;
        }
        let focused = self.is_focused(id);
        response.set_focused(focused);

        self.handle_text_mouse(id, field, text);

        if focused {
            let changed = self.edit_text(id, text);
            if changed {
                response.set_changed(true);
            }
        }
        // Focus may be released by Enter/Escape inside edit_text.
        let focused = self.is_focused(id);
        response.set_focused(focused);
        let edit = self.text_edit_state(id, text);
        response.set_has_selection(edit.anchor != edit.cursor);

        // --- Drawing ---
        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect: field,
            color: if response.hovered() || focused {
                colors.frame_hovered
            } else {
                colors.frame_bg
            },
            rounding: self.style().rounding,
            border_width: if focused {
                self.style().border_width.max(1.0)
            } else {
                self.style().border_width
            },
            border_color: if focused {
                colors.accent
            } else {
                colors.border
            },
        });

        let padding_x = self.style().frame_padding.x;
        let cursor_width = self.measure_text(&text[..edit.cursor]).x;
        let visible_width = (field.width() - padding_x * 2.0).max(1.0);
        // Shift the text left when the cursor passes the field's
        // right edge so the cursor (and the selection end) stays
        // visible.
        let scroll_x = (cursor_width - visible_width).max(0.0);
        // Center the measured line box (its height may exceed
        // font_size with a real font measurer), not font_size
        // itself, so text and cursor agree with the box the
        // backend draws.
        let line_height = self.measure_text("").y;
        let text_pos = Vec2::new(
            field.min.x + padding_x - scroll_x,
            field.min.y + (field.height() - line_height) * 0.5,
        );

        self.push_clip(field.shrink(1.0));
        // Selection highlight behind the text, only while focused
        // (an unfocused field keeps its selection state but does
        // not advertise it).
        if focused && edit.anchor != edit.cursor {
            let (start, end) = selection_range(edit);
            let start_x = text_pos.x + self.measure_text(&text[..start]).x;
            let end_x = text_pos.x + self.measure_text(&text[..end]).x;
            self.draw(DrawCommand::Rect {
                rect: Rect::new(
                    Vec2::new(start_x, text_pos.y),
                    Vec2::new((end_x - start_x).max(0.0), line_height),
                ),
                color: colors.selection,
                rounding: 0.0,
                border_width: 0.0,
                border_color: colors.selection,
            });
        }
        if !text.is_empty() {
            self.draw(DrawCommand::Text {
                pos: text_pos,
                text: text.clone(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
        // Blinking cursor: visible 0.6s, hidden 0.4s.
        if focused && self.elapsed_time() % 1.0 < 0.6 {
            let cursor_x = text_pos.x + cursor_width;
            self.draw(DrawCommand::Line {
                from: Vec2::new(cursor_x, field.min.y + 3.0),
                to: Vec2::new(cursor_x, field.min.y + field.height() - 3.0),
                color: colors.accent,
                width: 1.5,
            });
        }
        self.pop_clip();

        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: Vec2::new(
                    rect.min.x + field_width + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                text: display.to_string(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
        response
    }

    /// Stored edit state for field `id`, with cursor and anchor
    /// snapped to grapheme-cluster boundaries of the current text
    /// (the application may have replaced the string meanwhile).
    fn text_edit_state(&mut self, id: Id, text: &str) -> TextEditState {
        let edit = self
            .state_mut()
            .text_edits
            .entry(id)
            .or_insert_with(|| TextEditState {
                cursor: text.len(),
                anchor: text.len(),
            });
        edit.cursor = grapheme::snap_to_boundary(text, edit.cursor);
        edit.anchor = grapheme::snap_to_boundary(text, edit.anchor);
        *edit
    }

    fn store_text_edit(&mut self, id: Id, edit: TextEditState) {
        self.state_mut().text_edits.insert(id, edit);
    }

    /// The cluster boundary nearest to mouse x inside `field`,
    /// accounting for the current horizontal scroll.
    fn boundary_at_mouse(&mut self, id: Id, field: Rect, text: &str) -> usize {
        let padding_x = self.style().frame_padding.x;
        let cursor = self.text_edit_state(id, text).cursor;
        let cursor_width = self.measure_text(&text[..cursor]).x;
        let visible_width = (field.width() - padding_x * 2.0).max(1.0);
        let scroll_x = (cursor_width - visible_width).max(0.0);
        let target_x = self.input().mouse_pos.x - (field.min.x + padding_x - scroll_x);
        let mut best = 0usize;
        let mut best_dist = f32::MAX;
        for boundary in grapheme::boundaries(text) {
            let width = self.measure_text(&text[..boundary]).x;
            let dist = (width - target_x).abs();
            if dist < best_dist {
                best_dist = dist;
                best = boundary;
            }
        }
        best
    }

    /// Mouse selection: press places the cursor (Shift+press
    /// extends from the existing anchor, double press selects the
    /// word), dragging while held moves the cursor end.
    fn handle_text_mouse(&mut self, id: Id, field: Rect, text: &str) {
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let down = self.input().is_mouse_down(MouseButton::Left);
        if pressed && field.contains(self.input().mouse_pos) && self.is_focused(id) {
            let boundary = self.boundary_at_mouse(id, field, text);
            let now = self.elapsed_time();
            let mouse = self.input().mouse_pos;
            let double = matches!(
                self.state().last_text_press,
                Some((last_id, last_time, last_pos))
                    if last_id == id
                        && now - last_time <= DOUBLE_CLICK_SECS
                        && (mouse.x - last_pos.x).abs() <= 4.0
                        && (mouse.y - last_pos.y).abs() <= 4.0
            );
            self.state_mut().last_text_press = Some((id, now, mouse));
            let mut edit = self.text_edit_state(id, text);
            if double {
                let (start, end) = word_range(text, boundary);
                edit.anchor = start;
                edit.cursor = end;
            } else if self.input().modifiers.shift {
                // Extend the existing selection to the click point.
                edit.cursor = boundary;
            } else {
                edit.cursor = boundary;
                edit.anchor = boundary;
            }
            self.store_text_edit(id, edit);
        } else if down && self.is_active(id) && self.is_focused(id) {
            // Dragging: the anchor stays, the cursor follows the
            // mouse (clamped to cluster boundaries, also outside
            // the field horizontally thanks to drag capture).
            let boundary = self.boundary_at_mouse(id, field, text);
            let mut edit = self.text_edit_state(id, text);
            edit.cursor = boundary;
            self.store_text_edit(id, edit);
        }
    }

    /// Processes typing and edit keys for the focused field.
    /// Returns whether the contents changed.
    fn edit_text(&mut self, id: Id, text: &mut String) -> bool {
        let mut edit = self.text_edit_state(id, text);
        let mut changed = false;
        let modifiers = self.input().modifiers;

        // Characters typed on the platform (keyboard layout
        // applied). Shortcut keystrokes are not text — except
        // AltGr (Ctrl+Alt), whose characters are typed text on
        // layouts that use it for `@`, `€`, brackets, etc.
        if !modifiers.is_shortcut() {
            let typed = self.input().text_input.clone();
            for ch in typed.chars() {
                if !ch.is_control() {
                    delete_selection(text, &mut edit);
                    text.insert(edit.cursor, ch);
                    edit.cursor += ch.len_utf8();
                    edit.anchor = edit.cursor;
                    changed = true;
                }
            }
        }

        let keys = self.input().keys_pressed.clone();
        for key in keys {
            match key {
                // Select-all is a shortcut, not AltGr text input.
                Key::A if modifiers.is_shortcut() => {
                    edit.anchor = 0;
                    edit.cursor = text.len();
                }
                Key::Backspace => {
                    if delete_selection(text, &mut edit) {
                        changed = true;
                    } else if edit.cursor > 0 {
                        let prev = grapheme::prev_boundary(text, edit.cursor);
                        text.replace_range(prev..edit.cursor, "");
                        edit.cursor = prev;
                        edit.anchor = prev;
                        changed = true;
                    }
                }
                Key::Delete => {
                    if delete_selection(text, &mut edit) {
                        changed = true;
                    } else if edit.cursor < text.len() {
                        let next = grapheme::next_boundary(text, edit.cursor);
                        text.replace_range(edit.cursor..next, "");
                        changed = true;
                    }
                }
                Key::Left => {
                    if modifiers.shift {
                        edit.cursor = grapheme::prev_boundary(text, edit.cursor);
                    } else if edit.anchor != edit.cursor {
                        edit.cursor = edit.anchor.min(edit.cursor);
                        edit.anchor = edit.cursor;
                    } else {
                        edit.cursor = grapheme::prev_boundary(text, edit.cursor);
                        edit.anchor = edit.cursor;
                    }
                }
                Key::Right => {
                    if modifiers.shift {
                        edit.cursor = grapheme::next_boundary(text, edit.cursor);
                    } else if edit.anchor != edit.cursor {
                        edit.cursor = edit.anchor.max(edit.cursor);
                        edit.anchor = edit.cursor;
                    } else {
                        edit.cursor = grapheme::next_boundary(text, edit.cursor);
                        edit.anchor = edit.cursor;
                    }
                }
                Key::Home => {
                    edit.cursor = 0;
                    if !modifiers.shift {
                        edit.anchor = 0;
                    }
                }
                Key::End => {
                    edit.cursor = text.len();
                    if !modifiers.shift {
                        edit.anchor = edit.cursor;
                    }
                }
                Key::Enter | Key::Escape => self.clear_focus(),
                Key::Up | Key::Down | Key::Tab | Key::Space | Key::A => {}
            }
            // Keep both ends on cluster boundaries of the
            // (possibly edited) text.
            edit.cursor = grapheme::snap_to_boundary(text, edit.cursor);
            edit.anchor = grapheme::snap_to_boundary(text, edit.anchor);
        }

        self.store_text_edit(id, edit);
        changed
    }
}

/// Normalized `(start, end)` of the selection.
fn selection_range(edit: TextEditState) -> (usize, usize) {
    (edit.anchor.min(edit.cursor), edit.anchor.max(edit.cursor))
}

/// Removes the selected range, collapsing cursor and anchor to
/// its start. Returns whether anything was removed.
fn delete_selection(text: &mut String, edit: &mut TextEditState) -> bool {
    let (start, end) = selection_range(*edit);
    if start == end {
        return false;
    }
    text.replace_range(start..end, "");
    edit.cursor = start;
    edit.anchor = start;
    true
}

/// Word range around byte index `at`: expands over alphanumeric
/// and `_` clusters; on whitespace/punctuation selects the single
/// cluster at the position.
fn word_range(text: &str, at: usize) -> (usize, usize) {
    let bounds = grapheme::boundaries(text);
    if bounds.len() < 2 {
        return (0, text.len());
    }
    // Cluster index containing (or starting at) `at`; a click at
    // the very end belongs to the last cluster.
    let mut index = bounds
        .windows(2)
        .position(|w| at >= w[0] && at < w[1])
        .unwrap_or(bounds.len() - 2);
    let is_word = |cluster: &str| {
        cluster
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    };
    if !is_word(&text[bounds[index]..bounds[index + 1]]) {
        return (bounds[index], bounds[index + 1]);
    }
    while index > 0 && is_word(&text[bounds[index - 1]..bounds[index]]) {
        index -= 1;
    }
    let start = bounds[index];
    let mut end_index = index;
    while end_index + 1 < bounds.len() - 1
        && is_word(&text[bounds[end_index + 1]..bounds[end_index + 2]])
    {
        end_index += 1;
    }
    (start, bounds[end_index + 1])
}
