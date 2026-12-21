//! One frame of input handed by the platform/backend to the core.
//!
//! The FoxGui core knows nothing about winit, SDL, or the operating system.
//! The backend translates platform events into [`Input`], then
//! hands it to [`crate::FoxGui::begin_frame`]. This design makes the
//! core easy to test: tests just construct `Input` manually.

use crate::geometry::Vec2;

/// Mouse buttons.
///
/// `#[non_exhaustive]`: new variants (e.g. side buttons) may be
/// added without a breaking change. Code that `match`es this enum
/// must provide a wildcard `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MouseButton {
    /// Left (primary) button.
    Left,
    /// Right button.
    Right,
    /// Middle / wheel button.
    Middle,
}

impl MouseButton {
    fn index(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 1,
            Self::Middle => 2,
        }
    }
}

/// Basic keyboard keys recognized by the core.
///
/// This list is deliberately small for the MVP; backends can map platform
/// keys to the nearest variant, and the characters actually typed by the
/// user are handed over via [`Input::text_input`].
///
/// `#[non_exhaustive]`: the key list will grow. Code that
/// `match`es this enum must provide a wildcard `_` arm and
/// ignore keys it does not recognize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    /// Backspace: delete the character before the cursor.
    Backspace,
    /// Delete: delete the character after the cursor.
    Delete,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Home: start of line.
    Home,
    /// End: end of line.
    End,
    /// Enter / Return.
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Space.
    Space,
    /// The `A` key (used with Ctrl/Cmd for select-all in text fields).
    A,
}

/// Keyboard modifier state for one frame.
///
/// Backends fill this in from the platform (winit
/// `ModifiersChanged`, SDL mod state, ...). `command` is the
/// platform's primary shortcut modifier conceptually — Ctrl on
/// Windows/Linux, Cmd (Super) on macOS — but both are reported
/// separately so applications can tell them apart; text editing
/// treats either as the shortcut modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    /// Shift is held.
    pub shift: bool,
    /// Ctrl is held.
    pub ctrl: bool,
    /// Alt / Option is held.
    pub alt: bool,
    /// Super / Cmd / Windows key is held.
    pub super_key: bool,
}

impl Modifiers {
    /// No modifiers held.
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
        super_key: false,
    };
    /// Only Shift held.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    /// Only Ctrl held.
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };

    /// Whether a shortcut modifier (Ctrl or Super/Cmd) is held.
    pub fn command(&self) -> bool {
        self.ctrl || self.super_key
    }
}

/// An input snapshot for one frame.
///
/// - `mouse_pressed` / `mouse_released` are *edge* events on this frame.
/// - `mouse_down` is the current button state (held down).
/// - A positive `scroll_delta.y` means the user scrolled down
///   (content moves up), following the common mouse wheel convention.
/// - `text_input` contains the characters typed on this frame
///   (already accounting for the platform keyboard layout).
///
/// All positions and sizes are in **logical pixels** (logical points):
/// origin at the top-left of the drawing area, X axis right, Y axis down.
/// The backend converts physical platform coordinates to logical ones by
/// dividing by [`Input::pixels_per_point`]; the core never
/// multiplies anything by that factor (see
/// `docs/backend-contract.md`).
///
/// `#[non_exhaustive]`: new fields may be added without a breaking
/// change. Therefore `Input` cannot be constructed with a struct
/// literal outside this crate; start from [`Input::default`] or
/// [`Input::new`], then modify its fields (all fields remain public).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Input {
    /// Mouse position in logical pixels, top-left origin.
    pub mouse_pos: Vec2,
    /// Buttons currently held down: `[left, right, middle]`.
    pub mouse_down: [bool; 3],
    /// Buttons newly pressed on this frame.
    pub mouse_pressed: [bool; 3],
    /// Buttons newly released on this frame.
    pub mouse_released: [bool; 3],
    /// This frame's scroll delta. Positive `y` = scroll down.
    pub scroll_delta: Vec2,
    /// Keyboard keys newly pressed on this frame.
    pub keys_pressed: Vec<Key>,
    /// Keyboard keys currently held down.
    pub keys_down: Vec<Key>,
    /// Text characters typed on this frame.
    pub text_input: String,
    /// Keyboard modifiers held on this frame (Shift/Ctrl/Alt/Super).
    ///
    /// Backends must not also report shortcut keystrokes as typed
    /// text: with Ctrl/Cmd held, `text_input` should not contain
    /// the shortcut letter (see `docs/backend-contract.md`).
    pub modifiers: Modifiers,
    /// Duration of the previous frame in seconds.
    pub delta_time: f32,
    /// Drawing area size in logical pixels.
    pub window_size: Vec2,
    /// DPI scale factor: how many physical pixels per logical pixel
    /// (e.g. `2.0` on a Retina/HiDPI display, `1.0` on a regular display).
    ///
    /// The backend fills it in from the platform and converts physical events
    /// to logical ones before handing over this `Input`. The core only
    /// forwards it to [`crate::DrawData::pixels_per_point`] so the
    /// renderer can multiply logical coordinates into physical ones exactly
    /// once. Non-finite or non-positive values are sanitized by the
    /// core to `1.0` in `begin_frame`.
    pub pixels_per_point: f32,
}

impl Default for Input {
    fn default() -> Self {
        Self::new(Vec2::new(800.0, 600.0))
    }
}

impl Input {
    /// Empty input for a drawing area of size `window_size`.
    pub fn new(window_size: Vec2) -> Self {
        Self {
            mouse_pos: Vec2::new(-1.0, -1.0),
            mouse_down: [false; 3],
            mouse_pressed: [false; 3],
            mouse_released: [false; 3],
            scroll_delta: Vec2::ZERO,
            keys_pressed: Vec::new(),
            keys_down: Vec::new(),
            text_input: String::new(),
            modifiers: Modifiers::NONE,
            delta_time: 1.0 / 60.0,
            window_size,
            pixels_per_point: 1.0,
        }
    }

    /// Whether the mouse button is currently held down.
    pub fn is_mouse_down(&self, button: MouseButton) -> bool {
        self.mouse_down[button.index()]
    }

    /// Whether the mouse button was newly pressed on this frame.
    pub fn is_mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse_pressed[button.index()]
    }

    /// Whether the mouse button was newly released on this frame.
    pub fn is_mouse_released(&self, button: MouseButton) -> bool {
        self.mouse_released[button.index()]
    }

    /// Whether the keyboard key was newly pressed on this frame.
    pub fn is_key_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    /// Whether the keyboard key is currently held down.
    pub fn is_key_down(&self, key: Key) -> bool {
        self.keys_down.contains(&key)
    }

    /// The effective DPI scale factor: [`Input::pixels_per_point`]
    /// after sanitization (non-finite/non-positive values become
    /// `1.0`). This is the value the core uses and forwards.
    pub fn effective_pixels_per_point(&self) -> f32 {
        if self.pixels_per_point.is_finite() && self.pixels_per_point > 0.0 {
            self.pixels_per_point
        } else {
            1.0
        }
    }

    /// Return the same input with a given DPI scale factor.
    /// Invalid values are sanitized when the frame starts (see
    /// [`Input::effective_pixels_per_point`]).
    pub fn with_pixels_per_point(mut self, pixels_per_point: f32) -> Self {
        self.pixels_per_point = pixels_per_point;
        self
    }

    /// Return the same input with a given mouse position.
    /// Useful for backends and tests: `Input::default().with_mouse_pos(pos)`.
    pub fn with_mouse_pos(mut self, pos: Vec2) -> Self {
        self.mouse_pos = pos;
        self
    }

    /// Return the same input with a given scroll delta.
    pub fn with_scroll_delta(mut self, delta: Vec2) -> Self {
        self.scroll_delta = delta;
        self
    }

    /// Return the same input with given typed text.
    pub fn with_text_input(mut self, text: impl Into<String>) -> Self {
        self.text_input = text.into();
        self
    }

    /// Return the same input with given keyboard modifiers.
    /// Useful for backends and tests:
    /// `Input::default().with_modifiers(Modifiers::SHIFT)`.
    pub fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }

    /// Return the same input with one keyboard key
    /// newly pressed.
    pub fn with_key_pressed(mut self, key: Key) -> Self {
        self.keys_pressed.push(key);
        self
    }

    /// Mark a mouse button as pressed on this frame
    /// (also sets the held state). Useful for backends and tests.
    pub fn press_mouse(&mut self, button: MouseButton) {
        self.mouse_pressed[button.index()] = true;
        self.mouse_down[button.index()] = true;
    }

    /// Mark a mouse button as released on this frame.
    pub fn release_mouse(&mut self, button: MouseButton) {
        self.mouse_released[button.index()] = true;
        self.mouse_down[button.index()] = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_helpers() {
        let mut input = Input::default();
        assert!(!input.is_mouse_down(MouseButton::Left));
        input.press_mouse(MouseButton::Left);
        assert!(input.is_mouse_pressed(MouseButton::Left));
        assert!(input.is_mouse_down(MouseButton::Left));
        input.release_mouse(MouseButton::Left);
        assert!(input.is_mouse_released(MouseButton::Left));
        assert!(!input.is_mouse_down(MouseButton::Left));
    }
}
