//! Text measurement: the font-metrics injection point for backends.
//!
//! The FoxGui core has no font. Widget layout needs text sizes,
//! so measurement is abstracted behind the [`TextMeasurer`] trait:
//!
//! - By default, [`FoxGui`](crate::FoxGui) uses
//!   [`ApproxTextMeasurer`] — a deterministic estimate of `0.6 * font_size`
//!   per character (`0.35` for spaces) with height `font_size`. This is
//!   enough for MVP layout and headless tests, but **not accurate**
//!   for real fonts.
//! - A backend that has a font/atlas installs its own measurer
//!   via [`FoxGui::set_text_measurer`](crate::FoxGui::set_text_measurer).
//!   From then on all widgets (label, button, checkbox, slider,
//!   text input) use those metrics for layout, with no change to the
//!   widget API.
//!
//! ## Measurement result contract
//!
//! `measure(text, font_size)` returns a [`Vec2`] in logical pixels:
//!
//! - `x` is the *advance width*: the horizontal distance from the start of the
//!   text to the pen position after the last character. This is the width
//!   layout uses, so it must equal the width the backend actually draws
//!   for the same string and `font_size`.
//! - `y` is the line box height: the distance from the top edge
//!   pointed to by [`DrawCommand::Text::pos`](crate::DrawCommand::Text)
//!   to the bottom edge of the line. The backend places the baseline inside
//!   this box according to its font's ascent (see `docs/backend-contract.md`).
//! - Prefix widths must be non-decreasing: measuring a longer
//!   prefix of the same string must not return a smaller `x`
//!   than a shorter prefix. The core binary-searches prefix
//!   widths to map mouse clicks to cursor positions, and a
//!   measurer that violates this can make clicks land on a
//!   neighbouring cluster. Normal left-to-right font advances
//!   (and the built-in approximation) satisfy this.
//! - Text is a single line. The core does no wrapping, shaping,
//!   or RTL layout; that is the responsibility of the measurer/backend
//!   that installs it. A measurer that performs shaping must return the
//!   shaped advance, and the backend must draw that same shaped result,
//!   so layout and drawing agree.
//!
//! The core sanitizes measurer results before using them: non-finite or
//! negative widths/heights never enter layout (width becomes
//! `0.0`, height becomes `font_size`). A correct measurer will
//! never trigger this sanitization; it exists so a buggy measurer
//! does not poison the whole UI's geometry.

use crate::geometry::Vec2;

/// The ability to measure text at a given font size.
///
/// Implement this trait in your font backend, then install it with
/// [`FoxGui::set_text_measurer`](crate::FoxGui::set_text_measurer).
/// A closure `Fn(&str, f32) -> Vec2` also automatically satisfies this trait,
/// so a simple installation needs no new type:
///
/// ```rust
/// use foxgui::{FoxGui, Vec2};
///
/// let mut gui = FoxGui::new();
/// // Each character is half the font size wide, height = font_size.
/// gui.set_text_measurer(|text: &str, font_size: f32| {
///     Vec2::new(text.chars().count() as f32 * font_size * 0.5, font_size)
/// });
/// assert_eq!(gui.measure_text("hello").x, 40.0);
/// ```
pub trait TextMeasurer {
    /// Measure `text` at `font_size` (logical pixels).
    ///
    /// Return the advance width in `x` and the line box height in `y`,
    /// both in logical pixels. See the contract in the module documentation.
    fn measure(&self, text: &str, font_size: f32) -> Vec2;
}

impl<F> TextMeasurer for F
where
    F: Fn(&str, f32) -> Vec2,
{
    fn measure(&self, text: &str, font_size: f32) -> Vec2 {
        self(text, font_size)
    }
}

/// The core's default measurer: a deterministic, font-free estimate.
///
/// Width `0.6 * font_size` per character and `0.35 * font_size` for
/// spaces; height equal to `font_size`. This is an honest placeholder
/// until a backend installs real font metrics — do not
/// rely on its widths for pixel-perfect alignment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ApproxTextMeasurer;

impl TextMeasurer for ApproxTextMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Vec2 {
        let width: f32 = text
            .chars()
            .map(|c| {
                if c == ' ' {
                    font_size * 0.35
                } else {
                    font_size * 0.6
                }
            })
            .sum();
        Vec2::new(width, font_size)
    }
}

/// Sanitize `font_size` before handing it to the measurer and widgets:
/// non-finite or non-positive values become `0.0`, so no
/// NaN/negative geometry arises from a bad style.
pub(crate) fn sanitize_font_size(font_size: f32) -> f32 {
    if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        0.0
    }
}

/// Sanitize a measurer result: invalid width becomes `0.0`, invalid
/// height becomes `font_size` (already sanitized).
pub(crate) fn sanitize_measured(size: Vec2, font_size: f32) -> Vec2 {
    let width = if size.x.is_finite() && size.x > 0.0 {
        size.x
    } else {
        0.0
    };
    let height = if size.y.is_finite() && size.y > 0.0 {
        size.y
    } else {
        font_size
    };
    Vec2::new(width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_measurer_matches_documented_formula() {
        let measurer = ApproxTextMeasurer;
        // 5 characters * 0.6 * 16 = 48.0; space 0.35 * 16 = 5.6.
        assert_eq!(measurer.measure("hello", 16.0), Vec2::new(48.0, 16.0));
        assert_eq!(measurer.measure("a b", 16.0).x, 16.0 * (0.6 + 0.35 + 0.6));
        assert_eq!(measurer.measure("", 16.0), Vec2::new(0.0, 16.0));
    }

    #[test]
    fn closure_is_a_measurer() {
        let measurer =
            |text: &str, font_size: f32| Vec2::new(text.len() as f32 * font_size, font_size * 1.5);
        assert_eq!(measurer.measure("abc", 10.0), Vec2::new(30.0, 15.0));
    }

    #[test]
    fn sanitizers_reject_invalid_values() {
        assert_eq!(sanitize_font_size(16.0), 16.0);
        assert_eq!(sanitize_font_size(f32::NAN), 0.0);
        assert_eq!(sanitize_font_size(-4.0), 0.0);
        assert_eq!(sanitize_font_size(f32::INFINITY), 0.0);
        assert_eq!(
            sanitize_measured(Vec2::new(f32::NAN, -1.0), 16.0),
            Vec2::new(0.0, 16.0)
        );
        assert_eq!(
            sanitize_measured(Vec2::new(50.0, 20.0), 16.0),
            Vec2::new(50.0, 20.0)
        );
    }
}
