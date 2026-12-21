//! Visual style: colors, font size, spacing, rounding, and borders.
//!
//! [`Style`] is plain data owned by [`crate::FoxGui`]; users
//! can change it at any time via `gui.style_mut()`, and changes
//! take effect from the next widget drawn.

use crate::geometry::Vec2;

/// An RGBA color, 8 bits per channel, in the **sRGB** color space with
/// **straight** alpha (not premultiplied).
///
/// That means: the `r`/`g`/`b` channels are sRGB-encoded values like
/// web/CSS colors, and are not multiplied by alpha. A backend rendering to
/// an sRGB target can use them as-is; a backend with a linear pipeline
/// must convert RGB to linear (see
/// [`Color::to_linear_f32_array`]) and leave alpha as-is.
/// The expected blending is standard src-alpha
/// (`src.rgb * src.a + dst.rgb * (1 - src.a)`) in drawing order.
/// The full contract is in `docs/backend-contract.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel (255 = opaque).
    pub a: u8,
}

impl Color {
    /// Fully transparent color.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// Opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);

    /// Create an opaque RGB color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Create an RGBA color.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// The `[r, g, b, a]` representation as floats `0.0..=1.0`.
    ///
    /// RGB stays **sRGB-encoded** (no gamma conversion) and alpha
    /// straight, exactly like the original channel values. For a linear
    /// pipeline use [`Color::to_linear_f32_array`].
    pub fn to_f32_array(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// The `[r, g, b, a]` float representation with RGB converted from
    /// sRGB to **linear** (the standard sRGB transfer function), straight alpha
    /// as-is in `0.0..=1.0`.
    ///
    /// This is the form a GPU backend with a linear/sRGB framebuffer
    /// needs: colors are blended in linear space, then the device
    /// re-encodes the result to sRGB when displaying.
    pub fn to_linear_f32_array(self) -> [f32; 4] {
        fn srgb_to_linear(channel: u8) -> f32 {
            let c = f32::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        [
            srgb_to_linear(self.r),
            srgb_to_linear(self.g),
            srgb_to_linear(self.b),
            f32::from(self.a) / 255.0,
        ]
    }
}

/// The widget color palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Main text color.
    pub text: Color,
    /// Window/panel background.
    pub window_bg: Color,
    /// Window title bar background.
    pub title_bg: Color,
    /// Normal button background.
    pub button: Color,
    /// Button background when hovered.
    pub button_hovered: Color,
    /// Button background when pressed.
    pub button_active: Color,
    /// Field background (checkbox, slider track, text input).
    pub frame_bg: Color,
    /// Field background when hovered.
    pub frame_hovered: Color,
    /// Accent color: check mark, slider grab, text cursor.
    pub accent: Color,
    /// Separator line color.
    pub separator: Color,
    /// Window and field border color.
    pub border: Color,
    /// Text selection highlight (drawn behind selected text).
    pub selection: Color,
}

impl Default for Colors {
    fn default() -> Self {
        // A neutral, easy-to-read dark theme.
        Self {
            text: Color::rgb(235, 238, 245),
            window_bg: Color::rgba(32, 35, 43, 245),
            title_bg: Color::rgb(45, 50, 62),
            button: Color::rgb(58, 64, 78),
            button_hovered: Color::rgb(74, 82, 100),
            button_active: Color::rgb(96, 120, 170),
            frame_bg: Color::rgb(24, 27, 34),
            frame_hovered: Color::rgb(38, 42, 52),
            accent: Color::rgb(110, 160, 255),
            separator: Color::rgba(255, 255, 255, 60),
            border: Color::rgba(255, 255, 255, 40),
            selection: Color::rgba(110, 160, 255, 90),
        }
    }
}

/// All FoxGui visual style parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Color palette.
    pub colors: Colors,
    /// Font size in logical pixels.
    pub font_size: f32,
    /// Spacing between widgets: `x` horizontal, `y` vertical.
    pub item_spacing: Vec2,
    /// Padding inside a window (between the window edge and content).
    pub window_padding: Vec2,
    /// Padding inside a widget frame (e.g. a button).
    pub frame_padding: Vec2,
    /// Corner rounding radius for widget and window rects.
    pub rounding: f32,
    /// Border thickness; `0.0` means no border.
    pub border_width: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            colors: Colors::default(),
            font_size: 16.0,
            item_spacing: Vec2::new(8.0, 6.0),
            window_padding: Vec2::new(12.0, 10.0),
            frame_padding: Vec2::new(10.0, 5.0),
            rounding: 4.0,
            border_width: 1.0,
        }
    }
}

impl Style {
    /// Height of one widget frame row (text + vertical padding).
    pub fn frame_height(&self) -> f32 {
        self.font_size + self.frame_padding.y * 2.0
    }

    /// Sanitize the style's numeric values in place: non-finite or
    /// negative values become the nearest safe value
    /// (`font_size` at least 1, the rest at least 0). Called by the core in
    /// `begin_frame`, so a style modified by the user through public
    /// fields cannot produce negative/NaN geometry that would be
    /// confusing (finding S5 of the architecture review).
    pub(crate) fn sanitize(&mut self) {
        fn non_negative(value: f32) -> f32 {
            if value.is_finite() {
                // Bounded so geometry sums cannot overflow.
                value.clamp(0.0, 10_000.0)
            } else {
                0.0
            }
        }
        self.font_size = if self.font_size.is_finite() {
            self.font_size.clamp(1.0, 1_000.0)
        } else {
            16.0
        };
        self.item_spacing = Vec2::new(
            non_negative(self.item_spacing.x),
            non_negative(self.item_spacing.y),
        );
        self.window_padding = Vec2::new(
            non_negative(self.window_padding.x),
            non_negative(self.window_padding.y),
        );
        self.frame_padding = Vec2::new(
            non_negative(self.frame_padding.x),
            non_negative(self.frame_padding.y),
        );
        self.rounding = non_negative(self.rounding);
        self.border_width = non_negative(self.border_width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_to_f32_array() {
        assert_eq!(Color::WHITE.to_f32_array(), [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(Color::TRANSPARENT.to_f32_array(), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn default_style_is_sane() {
        let style = Style::default();
        assert!(style.font_size > 0.0);
        assert!(style.frame_height() > style.font_size);
    }
}
