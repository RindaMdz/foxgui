//! Simple single-line text input widget.
//!
//! Click the field **or its label** to focus (clicking the label
//! changes neither the contents nor the cursor); clicking inside
//! the field places the cursor at the nearest grapheme-cluster
//! boundary. Typing inserts at the cursor, Backspace/Delete remove
//! a whole cluster, Left/Right move by cluster, Home/End jump to
//! the ends, and Enter/Escape release focus. Text selection,
//! clipboard, and IME are not supported yet.

use crate::context::FoxGui;
use crate::draw::{DrawCommand, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::grapheme;
use crate::id::split_label;
use crate::input::{Key, MouseButton};
use crate::response::Response;

/// Preferred field width before available space limits it.
const PREFERRED_FIELD_WIDTH: f32 = 200.0;

impl FoxGui {
    /// Shows a single-line text input bound to the application's `text`.
    ///
    /// [`Response::changed`] is set on the frame the contents change.
    /// The cursor moves and deletes by grapheme cluster (see the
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

        // Clicking outside both the field and its label releases
        // focus. Clicking the label focuses via `interact` below
        // without changing text or cursor (S6).
        if self.input().is_mouse_pressed(MouseButton::Left)
            && !rect.contains(self.input().mouse_pos)
            && self.is_focused(id)
        {
            self.clear_focus();
        }

        let mut response = self.interact(id, rect);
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

        // Clicking inside the field places the cursor at the
        // nearest cluster boundary (never inside a cluster).
        if self.input().is_mouse_pressed(MouseButton::Left)
            && field.contains(self.input().mouse_pos)
        {
            let padding_x = self.style().frame_padding.x;
            let cursor = self.text_cursor(id, text);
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
            self.state_mut().text_cursors.insert(id, best);
        }

        if focused {
            let changed = self.edit_text(id, text);
            if changed {
                response.set_changed(true);
            }
        }
        // Focus may be released by Enter/Escape inside edit_text.
        let focused = self.is_focused(id);
        response.set_focused(focused);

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
        let cursor = self.text_cursor(id, text);
        // Shift the text left when the cursor passes the field's
        // right edge so the cursor stays visible.
        let cursor_width = self.measure_text(&text[..cursor]).x;
        let visible_width = (field.width() - padding_x * 2.0).max(1.0);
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

    /// Stored cursor position for field `id`, snapped to a
    /// grapheme-cluster boundary of the current `text`.
    fn text_cursor(&mut self, id: crate::id::Id, text: &str) -> usize {
        let cursor = self
            .state_mut()
            .text_cursors
            .entry(id)
            .or_insert(text.len());
        *cursor = grapheme::snap_to_boundary(text, *cursor);
        *cursor
    }

    /// Processes typing and edit keys for the focused field.
    /// Returns whether the contents changed.
    fn edit_text(&mut self, id: crate::id::Id, text: &mut String) -> bool {
        let mut cursor = self.text_cursor(id, text);
        let mut changed = false;

        // Characters typed on the platform (keyboard layout applied).
        let typed = self.input().text_input.clone();
        for ch in typed.chars() {
            if !ch.is_control() {
                text.insert(cursor, ch);
                cursor += ch.len_utf8();
                changed = true;
            }
        }

        let keys = self.input().keys_pressed.clone();
        for key in keys {
            match key {
                Key::Backspace => {
                    if cursor > 0 {
                        let prev = grapheme::prev_boundary(text, cursor);
                        text.replace_range(prev..cursor, "");
                        cursor = prev;
                        changed = true;
                    }
                }
                Key::Delete => {
                    if cursor < text.len() {
                        let next = grapheme::next_boundary(text, cursor);
                        text.replace_range(cursor..next, "");
                        changed = true;
                    }
                }
                Key::Left => cursor = grapheme::prev_boundary(text, cursor),
                Key::Right => cursor = grapheme::next_boundary(text, cursor),
                Key::Home => cursor = 0,
                Key::End => cursor = text.len(),
                Key::Enter | Key::Escape => self.clear_focus(),
                Key::Up | Key::Down | Key::Tab | Key::Space => {}
            }
        }

        self.state_mut().text_cursors.insert(id, cursor);
        changed
    }
}
