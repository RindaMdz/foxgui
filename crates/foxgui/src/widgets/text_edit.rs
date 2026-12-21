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
    /// already built this frame (see [`crate::Id`]).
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

        // `edit_text` hands back the final state so the drawing
        // code below does not have to read (and re-snap) it again.
        let (changed, edit) = if focused {
            self.edit_text(id, text)
        } else {
            (false, self.text_edit_state(id, text))
        };
        if changed {
            response.set_changed(true);
        }
        // Focus may be released by Enter/Escape inside edit_text.
        let focused = self.is_focused(id);
        response.set_focused(focused);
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
            self.draw_text(text_pos, text, colors.text);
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
            self.draw_text(
                Vec2::new(
                    rect.min.x + field_width + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                display,
                colors.text,
            );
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
    ///
    /// Binary search over the grapheme boundaries, so a click or
    /// drag frame measures O(log n) prefixes instead of every
    /// prefix. This relies on prefix advance widths being
    /// non-decreasing as the prefix grows, which holds for the
    /// built-in approximation and for normal left-to-right font
    /// advances (see the [`crate::TextMeasurer`] contract).
    /// The boundary list itself is built in a scratch buffer
    /// whose capacity is retained across frames.
    fn boundary_at_mouse(&mut self, field: Rect, text: &str, cursor: usize) -> usize {
        let padding_x = self.style().frame_padding.x;
        let cursor_width = self.measure_text(&text[..cursor]).x;
        let visible_width = (field.width() - padding_x * 2.0).max(1.0);
        let scroll_x = (cursor_width - visible_width).max(0.0);
        let target_x = self.input().mouse_pos.x - (field.min.x + padding_x - scroll_x);
        let mut bounds = self.take_boundary_scratch();
        grapheme::boundaries_into(text, &mut bounds);
        let best = nearest_boundary(&bounds, target_x, |boundary| {
            self.measure_text(&text[..boundary]).x
        });
        self.restore_boundary_scratch(bounds);
        best
    }

    /// Mouse selection: press places the cursor (Shift+press
    /// extends from the existing anchor, double press selects the
    /// word), dragging while held moves the cursor end.
    fn handle_text_mouse(&mut self, id: Id, field: Rect, text: &str) {
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let down = self.input().is_mouse_down(MouseButton::Left);
        if pressed && field.contains(self.input().mouse_pos) && self.is_focused(id) {
            let mut edit = self.text_edit_state(id, text);
            let boundary = self.boundary_at_mouse(field, text, edit.cursor);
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
            let mut edit = self.text_edit_state(id, text);
            edit.cursor = self.boundary_at_mouse(field, text, edit.cursor);
            self.store_text_edit(id, edit);
        }
    }

    /// Processes typing and edit keys for the focused field.
    /// Returns whether the contents changed, plus the final edit
    /// state (already stored).
    fn edit_text(&mut self, id: Id, text: &mut String) -> (bool, TextEditState) {
        let mut edit = self.text_edit_state(id, text);
        let mut changed = false;
        let modifiers = self.input().modifiers;

        // Characters typed on the platform (keyboard layout
        // applied). Shortcut keystrokes are not text — except
        // AltGr (Ctrl+Alt), whose characters are typed text on
        // layouts that use it for `@`, `€`, brackets, etc.
        if !modifiers.is_shortcut() {
            // Take the typed text out instead of cloning it; it is
            // put back below so `input()` still reports this
            // frame's text to widgets built afterwards. No
            // application code runs in between.
            let typed = self.take_typed_text();
            for ch in typed.chars() {
                if !ch.is_control() {
                    delete_selection(text, &mut edit);
                    text.insert(edit.cursor, ch);
                    edit.cursor += ch.len_utf8();
                    edit.anchor = edit.cursor;
                    changed = true;
                }
            }
            self.restore_typed_text(typed);
        }

        // Same take-and-restore for the key list: the loop below
        // needs `&mut self` (focus release), so it cannot iterate
        // the input in place, and cloning would allocate per
        // focused frame.
        let keys = self.take_keys_pressed();
        for key in &keys {
            let key = *key;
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
        self.restore_keys_pressed(keys);

        self.store_text_edit(id, edit);
        (changed, edit)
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
///
/// One allocation-free pass over the cluster boundaries: the
/// current word run's start is tracked while scanning toward
/// `at`, then the scan continues to the run's end.
fn word_range(text: &str, at: usize) -> (usize, usize) {
    fn is_word(cluster: &str) -> bool {
        cluster
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    }
    if text.is_empty() {
        return (0, 0);
    }
    let mut bounds = grapheme::boundaries(text);
    let mut cluster_start = bounds.next().unwrap_or(0);
    let mut word_run_start: Option<usize> = None;
    for cluster_end in &mut bounds {
        let word = is_word(&text[cluster_start..cluster_end]);
        if word && word_run_start.is_none() {
            word_run_start = Some(cluster_start);
        }
        // The cluster containing `at`; a click at the very end
        // belongs to the last cluster.
        let is_target = (at >= cluster_start && at < cluster_end)
            || (at >= text.len() && cluster_end == text.len());
        if is_target {
            if !word {
                return (cluster_start, cluster_end);
            }
            let start = word_run_start.unwrap_or(cluster_start);
            let mut end = cluster_end;
            let mut next_start = cluster_end;
            for next_end in bounds {
                if !is_word(&text[next_start..next_end]) {
                    break;
                }
                end = next_end;
                next_start = next_end;
            }
            return (start, end);
        }
        if !word {
            word_run_start = None;
        }
        cluster_start = cluster_end;
    }
    (0, text.len())
}

/// The boundary in `bounds` whose prefix width (from `width_of`)
/// is nearest to `target_x`; ties go to the earlier boundary.
///
/// `width_of` must be non-decreasing over `bounds` (prefix
/// advance widths). Under that assumption this returns exactly
/// what a linear scan for the minimum `|width - target_x|`
/// (strict `<`, so earliest wins ties) would return — including
/// plateaus of equal widths, where the earliest boundary of the
/// plateau is chosen — while calling `width_of` only O(log n)
/// times.
fn nearest_boundary(
    bounds: &[usize],
    target_x: f32,
    mut width_of: impl FnMut(usize) -> f32,
) -> usize {
    debug_assert!(!bounds.is_empty());
    if bounds.len() == 1 || !target_x.is_finite() || target_x <= 0.0 {
        // A single boundary, a non-finite target (the linear
        // scan's distances are then never `< f32::MAX`, so it
        // keeps the first boundary), or a target at/before the
        // text start (widths are non-negative and
        // non-decreasing, so the first boundary is nearest).
        return bounds[0];
    }
    // Lower bound: first index whose width is >= target_x.
    let (mut lo, mut hi) = (0, bounds.len());
    let mut left_width = None;
    let mut right_width = None;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let width = width_of(bounds[mid]);
        if width < target_x {
            lo = mid + 1;
            left_width = Some(width);
        } else {
            hi = mid;
            right_width = Some(width);
        }
    }
    if lo == 0 {
        return bounds[0];
    }
    let left = lo - 1;
    // Invariant of the search above: `left_width` holds the
    // width probed at `bounds[left]` (the last probe that moved
    // `lo`), and `right_width` the width at `bounds[lo]` when
    // `lo < bounds.len()`. The fallbacks re-measure rather than
    // panic if that reasoning ever breaks.
    let left_width = left_width.unwrap_or_else(|| width_of(bounds[left]));
    if lo < bounds.len() {
        let right_width = right_width.unwrap_or_else(|| width_of(bounds[lo]));
        if right_width - target_x < target_x - left_width {
            return bounds[lo];
        }
    }
    // The left side wins or ties. If several boundaries share
    // `left_width` (zero-width clusters), the linear scan picks
    // the earliest of them; find it with a second lower-bound
    // search for `left_width`.
    let (mut lo, mut hi) = (0, left);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if width_of(bounds[mid]) < left_width {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    bounds[lo]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original linear scan, kept as the reference oracle.
    fn nearest_boundary_linear(
        bounds: &[usize],
        target_x: f32,
        width_of: impl Fn(usize) -> f32,
    ) -> usize {
        let mut best = 0usize;
        let mut best_dist = f32::MAX;
        for &boundary in bounds {
            let dist = (width_of(boundary) - target_x).abs();
            if dist < best_dist {
                best_dist = dist;
                best = boundary;
            }
        }
        best
    }

    #[test]
    fn nearest_boundary_matches_linear_scan() {
        // Deterministic pseudo-random non-decreasing width
        // tables, including zero-width plateaus, checked against
        // the linear scan over a sweep of targets.
        let mut seed = 0x1234_5678u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        for _ in 0..40 {
            let n = 1 + (next() % 60) as usize;
            let bounds: Vec<usize> = (0..=n).collect();
            let mut widths = vec![0.0f32];
            for _ in 0..n {
                // Steps of 0 (plateau), 1, 2.5, or 7 pixels.
                let step = [0.0, 1.0, 2.5, 7.0][(next() % 4) as usize];
                widths.push(widths.last().copied().unwrap_or(0.0) + step);
            }
            let total = *widths.last().unwrap_or(&0.0);
            let mut target = -5.0;
            while target <= total + 5.0 {
                let expected = nearest_boundary_linear(&bounds, target, |b| widths[b]);
                let actual = nearest_boundary(&bounds, target, |b| widths[b]);
                assert_eq!(actual, expected, "widths={widths:?} target={target}");
                target += 0.7;
            }
        }
    }

    #[test]
    fn nearest_boundary_calls_width_log_times() {
        let bounds: Vec<usize> = (0..=500).collect();
        let mut calls = 0;
        let found = nearest_boundary(&bounds, 250.4, |b| {
            calls += 1;
            b as f32
        });
        assert_eq!(found, 250);
        assert!(calls <= 20, "width_of called {calls} times for 501 bounds");
    }

    #[test]
    fn word_range_cases() {
        assert_eq!(word_range("", 0), (0, 0));
        assert_eq!(word_range("hello world", 2), (0, 5));
        assert_eq!(word_range("hello world", 5), (5, 6)); // the space
        assert_eq!(word_range("hello world", 11), (6, 11)); // end = last word
        assert_eq!(word_range("foo_bar baz", 4), (0, 7));
        assert_eq!(word_range("a🇮🇩b", 1), (1, 1 + "🇮🇩".len()));
        assert_eq!(word_range("hi!", 2), (2, 3)); // punctuation alone
    }
}
