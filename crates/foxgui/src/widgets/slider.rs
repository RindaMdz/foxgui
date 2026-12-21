//! The numeric slider widget: drag with the mouse, or use the left/right
//! arrow keys while the slider holds focus.
//!
//! ## Range and invalid-value semantics
//!
//! The slider never panics and never produces draw commands with
//! NaN/inf coordinates, whatever range and value the application passes:
//!
//! - A reversed range (`10.0..=0.0`) is swapped to `0.0..=10.0`.
//! - A `NaN` bound is replaced by the other bound; both bounds `NaN` become
//!   `0.0..=0.0`.
//! - Infinite bounds (`±inf`) are clamped to `±f32::MAX`.
//! - A `NaN` value is replaced by the range's lower bound; `±inf` values and
//!   out-of-range values are clamped into the range.
//!
//! ## Label interaction area
//!
//! The whole slider rect (track + label) is the hover/focus area, but
//! the value only changes if the drag **starts on the track**. Clicking
//! the label only gives keyboard focus (left/right arrows still
//! work) and does not make the value jump; dragging from the label into
//! the track while holding the button does not change the value either. This
//! is the least surprising behavior: the label is a caption,
//! not part of the track.
//!
//! Inside a collapsed window (suppressed content) a slider does
//! not touch the application's value at all — not even to clamp
//! it — and reports `changed == false`. Clamping/sanitization
//! applies from the first frame the slider is visible again, and
//! that frame reports `changed == true` if the value moved.
//! `changed` always means the value really is different after
//! the call, however small the movement.
//!
//! This sanitization also applies to [`crate::FoxGui::slider_int`]
//! (reversed ranges are swapped), which is computed with integer and
//! `f64` arithmetic — not via `f32` — so large values above 2^24
//! do not silently change without interaction.

use std::ops::RangeInclusive;

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::{Rect, Vec2};
use crate::id::split_label;
use crate::input::{Key, MouseButton};
use crate::response::Response;

/// Desired slider track width before being limited by available space.
const PREFERRED_TRACK_WIDTH: f32 = 180.0;

/// Result of the slider interaction stage, before the caller computes the final value.
struct SliderInteraction {
    response: Response,
    /// Full layout rect (track + label).
    rect: Rect,
    /// Track rect only.
    track: Rect,
    /// Measured label size, reused when drawing so the label is
    /// not measured twice per frame.
    label_size: Vec2,
    /// Track fraction `0.0..=1.0` from the mouse position, if the user is
    /// dragging or has just clicked the track.
    dragged_fraction: Option<f64>,
    /// This frame's keyboard arrow direction: -1, 0, or +1 steps.
    key_direction: i32,
}

/// Sanitize `f32` slider range bounds into a finite `(min, max)` pair
/// with `min <= max`. See the module documentation.
fn sanitize_bounds(start: f32, end: f32) -> (f64, f64) {
    let (mut min, mut max) = (f64::from(start), f64::from(end));
    if min.is_nan() && max.is_nan() {
        return (0.0, 0.0);
    }
    if min.is_nan() {
        min = max;
    }
    if max.is_nan() {
        max = min;
    }
    // Infinite bounds become ±f32::MAX so the span stays finite.
    let limit = f64::from(f32::MAX);
    min = min.clamp(-limit, limit);
    max = max.clamp(-limit, limit);
    if min > max {
        std::mem::swap(&mut min, &mut max);
    }
    (min, max)
}

/// Sanitize a slider value: `NaN` becomes `min`, the rest is clamped
/// to `min..=max` (both already finite and ordered).
fn sanitize_value(value: f32, min: f64, max: f64) -> f64 {
    let value = f64::from(value);
    if value.is_nan() {
        min
    } else {
        value.clamp(min, max)
    }
}

impl FoxGui {
    /// Show an `f32` slider within `range` (inclusive at both ends).
    ///
    /// The value is always clamped into the range. Dragging the mouse over
    /// the track changes the value and sets [`Response::changed`]. Reversed
    /// ranges are swapped, `NaN`/infinite bounds and values are sanitized —
    /// see the `widgets::slider` module documentation for the exact semantics.
    /// This slider never panics because of its range or value.
    ///
    /// # Panics
    ///
    /// Panics if another interactive widget with the same Id was
    /// already built this frame (see [`crate::Id`]).
    pub fn slider(&mut self, label: &str, value: &mut f32, range: RangeInclusive<f32>) -> Response {
        let (min, max) = sanitize_bounds(*range.start(), *range.end());
        let span = max - min;
        let old = *value;
        let mut current = sanitize_value(old, min, max);

        let interaction = self.slider_interaction(label);
        if self.is_suppressed() {
            // Suppressed (collapsed window): never mutate the
            // application's value, not even to clamp it.
            return interaction.response;
        }
        if let Some(fraction) = interaction.dragged_fraction {
            current = min + fraction * span;
        }
        if interaction.key_direction != 0 {
            current += f64::from(interaction.key_direction) * span / 100.0;
        }
        current = current.clamp(min, max);
        // `current` is finite and within ±f32::MAX, so the cast is safe.
        *value = current as f32;

        let mut response = interaction.response;
        // `changed` means the value really moved, however small
        // (a NaN old value always counts: it was sanitized).
        if old.is_nan() || *value != old {
            response.set_changed(true);
        }

        let fraction = if span > 0.0 {
            (current - min) / span
        } else {
            0.0
        };
        let value_text = format!("{value:.2}");
        self.draw_slider(label, &interaction, fraction, value_text);
        response
    }

    /// Show an integer slider within `range` (inclusive).
    ///
    /// Computed with integer/`f64` arithmetic, not via `f32`,
    /// so large values (above 2^24) do not lose precision and
    /// do not change without interaction. Reversed ranges are swapped;
    /// out-of-range values are clamped. Keyboard arrows step by
    /// `max(1, span / 100)`.
    ///
    /// # Panics
    ///
    /// Panics if another interactive widget with the same Id was
    /// already built this frame (see [`crate::Id`]).
    pub fn slider_int(
        &mut self,
        label: &str,
        value: &mut i32,
        range: RangeInclusive<i32>,
    ) -> Response {
        let (mut min, mut max) = (i64::from(*range.start()), i64::from(*range.end()));
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        let span = max - min;
        let old = *value;
        let mut current = i64::from(old).clamp(min, max);

        let interaction = self.slider_interaction(label);
        if self.is_suppressed() {
            // Suppressed (collapsed window): never mutate the
            // application's value, not even to clamp it.
            return interaction.response;
        }
        if let Some(fraction) = interaction.dragged_fraction {
            // span <= 2^32 - 1 is exactly representable in f64; the result is rounded
            // to the nearest integer, then clamped again for safety.
            current = min + (fraction * span as f64).round() as i64;
        }
        if interaction.key_direction != 0 {
            let step = (span / 100).max(1);
            current += i64::from(interaction.key_direction) * step;
        }
        current = current.clamp(min, max);
        // `current` is within the sanitized i32 range, so the cast is safe.
        *value = current as i32;

        let mut response = interaction.response;
        if *value != old {
            response.set_changed(true);
        }

        let fraction = if span > 0 {
            (current - min) as f64 / span as f64
        } else {
            0.0
        };
        let value_text = value.to_string();
        self.draw_slider(label, &interaction, fraction, value_text);
        response
    }

    /// Shared slider stage: layout allocation, mouse/keyboard interaction,
    /// and drag fraction computation. The final value is computed by the caller
    /// so `f32` and `i32` each use the right arithmetic.
    fn slider_interaction(&mut self, label: &str) -> SliderInteraction {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let spacing = self.style().item_spacing.x;
        let available = self.available_width();
        let track_width = PREFERRED_TRACK_WIDTH
            .min((available - text_size.x - spacing).max(60.0))
            .max(40.0);
        let size = Vec2::new(
            track_width + spacing + text_size.x,
            self.style().frame_height(),
        );
        let rect = self.allocate(size);
        let track = Rect::new(rect.min, Vec2::new(track_width, rect.height()));
        let id = self.make_id(label);
        self.register_interactive_id(id, label);
        let response = self.interact_keyboard(id, rect);

        // A drag is only valid if the press started on the track, not the
        // label (S6). Record the drag origin when the button is first pressed;
        // a clicked label only gives focus via `interact`.
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let released = self.input().is_mouse_released(MouseButton::Left);
        if pressed && response.hovered() && track.contains(self.input().mouse_pos) {
            self.state_mut().slider_drag_id = Some(id);
        }
        let drag_from_track = self.state().slider_drag_id == Some(id);

        // Mouse drag: active while the button is held, including when the mouse
        // leaves the track (the fraction is clamped). A release-click on the track
        // is also applied via `clicked`.
        let dragging = drag_from_track
            && ((self.is_active(id) && self.input().is_mouse_down(MouseButton::Left))
                || response.clicked());
        let dragged_fraction = if dragging && !self.is_suppressed() && track.width() > 0.0 {
            let fraction = f64::from((self.input().mouse_pos.x - track.min.x) / track.width());
            // A NaN mouse position from the backend must not poison the value.
            fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))
        } else {
            None
        };

        if released && self.state().slider_drag_id == Some(id) {
            self.state_mut().slider_drag_id = None;
        }

        // Keyboard arrows while focused. One step per press
        // event, including repeats reported in the same frame.
        let mut key_direction = 0;
        if response.focused() {
            for key in &self.input().keys_pressed {
                match key {
                    Key::Left => key_direction -= 1,
                    Key::Right => key_direction += 1,
                    _ => {}
                }
            }
        }

        SliderInteraction {
            response,
            rect,
            track,
            label_size: text_size,
            dragged_fraction,
            key_direction,
        }
    }

    /// Draw the slider track, fill, grab, value, and label.
    /// `fraction` is clamped to `0.0..=1.0`; non-finite values become 0,
    /// so drawing coordinates are always finite.
    fn draw_slider(
        &mut self,
        label: &str,
        interaction: &SliderInteraction,
        fraction: f64,
        value_text: String,
    ) {
        let (display, _) = split_label(label);
        let text_size = interaction.label_size;
        let spacing = self.style().item_spacing.x;
        let rect = interaction.rect;
        let track = interaction.track;
        let ratio = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect: track,
            color: if interaction.response.hovered() {
                colors.frame_hovered
            } else {
                colors.frame_bg
            },
            rounding: self.style().rounding,
            border_width: self.style().border_width,
            border_color: colors.border,
        });
        if ratio > 0.0 {
            self.draw(DrawCommand::Rect {
                rect: Rect::new(track.min, Vec2::new(track.width() * ratio, track.height())),
                color: colors.button_active,
                rounding: self.style().rounding,
                border_width: 0.0,
                border_color: crate::style::Color::TRANSPARENT,
            });
        }
        let grab_radius = track.height() * 0.32;
        self.draw(DrawCommand::Circle {
            center: Vec2::new(
                track.min.x + track.width() * ratio,
                track.min.y + track.height() * 0.5,
            ),
            radius: grab_radius,
            color: colors.accent,
        });

        // The formatted value string is moved into the draw
        // command as-is; formatting it again (or copying it)
        // would allocate a second time per frame. This code only
        // runs when the slider is visible, so the string is
        // never built for suppressed content.
        let value_size = self.measure_text(&value_text);
        self.draw(DrawCommand::Text {
            pos: Vec2::new(
                track.min.x + (track.width() - value_size.x) * 0.5,
                track.min.y + (track.height() - value_size.y) * 0.5,
            ),
            text: value_text,
            color: colors.text,
            font_size: self.style().font_size,
        });
        if !display.is_empty() {
            self.draw_text(
                Vec2::new(
                    rect.min.x + track.width() + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                display,
                colors.text,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_bounds_swaps_reversed_and_replaces_nan() {
        assert_eq!(sanitize_bounds(1.0, 0.0), (0.0, 1.0));
        assert_eq!(sanitize_bounds(f32::NAN, 2.0), (2.0, 2.0));
        assert_eq!(sanitize_bounds(2.0, f32::NAN), (2.0, 2.0));
        assert_eq!(sanitize_bounds(f32::NAN, f32::NAN), (0.0, 0.0));
        let (min, max) = sanitize_bounds(f32::NEG_INFINITY, f32::INFINITY);
        assert!(min.is_finite() && max.is_finite() && min < max);
    }

    #[test]
    fn sanitize_value_replaces_nan_and_clamps() {
        assert_eq!(sanitize_value(f32::NAN, 2.0, 5.0), 2.0);
        assert_eq!(sanitize_value(f32::INFINITY, 0.0, 1.0), 1.0);
        assert_eq!(sanitize_value(-3.0, 0.0, 1.0), 0.0);
        assert_eq!(sanitize_value(0.25, 0.0, 1.0), 0.25);
    }
}
