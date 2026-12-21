//! winit platform integration: OS events → [`foxgui::Input`].
//!
//! Follows items 2 and 7 of the `docs/backend-contract.md` contract:
//! physical event coordinates are **divided** by `pixels_per_point` into
//! logical pixels before entering `Input`; scroll and delta time are not
//! scaled; a positive `scroll_delta.y` means scrolling down.
//!
//! [`InputAccumulator`] collects events between two frames,
//! then [`InputAccumulator::take_input`] hands them over as a
//! one-frame snapshot and resets the edge events (press/release, scroll,
//! text, new keys) while preserving the ongoing state
//! (mouse position, held buttons, size, scale).

use foxgui::{Input, Key, Modifiers, Vec2};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

/// Converts a physical platform coordinate into core logical pixels.
pub fn physical_to_logical(physical: f64, pixels_per_point: f32) -> f32 {
    let scale = sanitize_scale(pixels_per_point);
    (physical / f64::from(scale)) as f32
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Mapping from winit physical keys to the keys the core recognizes.
/// `None` means the core does not know that key yet and the event is
/// ignored for `keys_pressed`/`keys_down` purposes (typed characters
/// still come in via `text_input`).
pub fn map_key(code: KeyCode) -> Option<Key> {
    Some(match code {
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        KeyCode::Escape => Key::Escape,
        KeyCode::Tab => Key::Tab,
        KeyCode::Space => Key::Space,
        KeyCode::KeyA => Key::A,
        _ => return None,
    })
}

/// Converts a winit scroll delta into core units (notches/lines,
/// positive `y` = scroll down).
///
/// winit reports the opposite direction (positive = content moves
/// down/right, i.e. the wheel was scrolled up), so the sign is flipped.
/// Pixel deltas (touchpad) are divided by 24: 24 pixels equal one notch,
/// which in the core shifts window content by 24 logical pixels — so
/// touchpad scrolling feels 1:1 with finger movement.
pub fn scroll_to_core(delta: MouseScrollDelta) -> Vec2 {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => Vec2::new(-x, -y),
        MouseScrollDelta::PixelDelta(pos) => {
            Vec2::new(-(pos.x as f32) / 24.0, -(pos.y as f32) / 24.0)
        }
    }
}

/// Whether a keystroke with these modifiers is a shortcut whose
/// text must not be reported as typed input. Ctrl+Alt is AltGr
/// (as Windows reports it), which produces typed characters on
/// many layouts, so it is not a shortcut.
fn is_shortcut(modifiers: Modifiers) -> bool {
    modifiers.command() && !(modifiers.ctrl && modifiers.alt && !modifiers.super_key)
}

fn mouse_index(button: MouseButton) -> Option<usize> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Right => Some(1),
        MouseButton::Middle => Some(2),
        _ => None,
    }
}

/// Collects winit events between frames.
///
/// One instance per window. Call
/// [`InputAccumulator::handle_event`] for each `WindowEvent`,
/// keep size/scale up to date via
/// [`InputAccumulator::set_window_geometry`] (or let the resize/scale
/// events fill them in), then take a per-frame snapshot
/// with [`InputAccumulator::take_input`].
#[derive(Debug, Clone)]
pub struct InputAccumulator {
    mouse_pos: Vec2,
    mouse_down: [bool; 3],
    mouse_pressed: [bool; 3],
    mouse_released: [bool; 3],
    scroll_delta: Vec2,
    keys_pressed: Vec<Key>,
    keys_down: Vec<Key>,
    modifiers: Modifiers,
    text_input: String,
    window_size_logical: Vec2,
    pixels_per_point: f32,
}

impl Default for InputAccumulator {
    fn default() -> Self {
        Self::new()
    }
}

impl InputAccumulator {
    /// Empty accumulator: mouse outside the area, scale 1.0.
    pub fn new() -> Self {
        Self {
            mouse_pos: Vec2::new(-1.0, -1.0),
            mouse_down: [false; 3],
            mouse_pressed: [false; 3],
            mouse_released: [false; 3],
            scroll_delta: Vec2::ZERO,
            keys_pressed: Vec::new(),
            keys_down: Vec::new(),
            modifiers: Modifiers::NONE,
            text_input: String::new(),
            window_size_logical: Vec2::new(800.0, 600.0),
            pixels_per_point: 1.0,
        }
    }

    /// Current DPI scale factor.
    pub fn pixels_per_point(&self) -> f32 {
        self.pixels_per_point
    }

    /// Updates window geometry from the platform source of truth:
    /// the physical drawing-area size and the scale factor. The logical size
    /// is derived by dividing the physical size by the scale.
    pub fn set_window_geometry(&mut self, physical_width: u32, physical_height: u32, scale: f32) {
        self.pixels_per_point = sanitize_scale(scale);
        self.window_size_logical = Vec2::new(
            physical_width as f32 / self.pixels_per_point,
            physical_height as f32 / self.pixels_per_point,
        );
    }

    /// Processes one winit window event.
    ///
    /// Events irrelevant to the core (redraw, theme, etc.) are
    /// ignored. Returns `true` if the event affects GUI input
    /// (useful for deciding whether to redraw).
    pub fn handle_event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = Vec2::new(
                    physical_to_logical(position.x, self.pixels_per_point),
                    physical_to_logical(position.y, self.pixels_per_point),
                );
                true
            }
            WindowEvent::CursorLeft { .. } => {
                // Outside the drawing area: no hover.
                self.mouse_pos = Vec2::new(-10_000.0, -10_000.0);
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let Some(index) = mouse_index(*button) else {
                    return false;
                };
                match state {
                    ElementState::Pressed => {
                        if !self.mouse_down[index] {
                            self.mouse_pressed[index] = true;
                        }
                        self.mouse_down[index] = true;
                    }
                    ElementState::Released => {
                        self.mouse_released[index] = true;
                        self.mouse_down[index] = false;
                    }
                }
                true
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let core = scroll_to_core(*delta);
                self.scroll_delta = self.scroll_delta + core;
                true
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = Modifiers {
                    shift: state.shift_key(),
                    ctrl: state.control_key(),
                    alt: state.alt_key(),
                    super_key: state.super_key(),
                };
                true
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_key_event(event);
                true
            }
            WindowEvent::Resized(size) => {
                self.window_size_logical = Vec2::new(
                    size.width as f32 / self.pixels_per_point,
                    size.height as f32 / self.pixels_per_point,
                );
                true
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                // Logical size is preserved; the new physical size will
                // arrive via Resized / set_window_geometry.
                self.pixels_per_point = sanitize_scale(*scale_factor as f32);
                true
            }
            WindowEvent::Focused(false) => {
                // Avoid buttons getting "stuck held" when focus is lost in
                // the middle of a drag/typing.
                self.mouse_down = [false; 3];
                self.keys_down.clear();
                self.modifiers = Modifiers::NONE;
                true
            }
            _ => false,
        }
    }

    fn handle_key_event(&mut self, event: &KeyEvent) {
        if let PhysicalKey::Code(code) = event.physical_key {
            if let Some(key) = map_key(code) {
                match event.state {
                    ElementState::Pressed => {
                        // Repeats are also recorded as pressed so
                        // Backspace/arrows repeat while held.
                        self.keys_pressed.push(key);
                        if !self.keys_down.contains(&key) {
                            self.keys_down.push(key);
                        }
                    }
                    ElementState::Released => {
                        self.keys_down.retain(|k| *k != key);
                    }
                }
            }
        }
        // Shortcut keystrokes (Ctrl/Cmd+...) are not typed text.
        // AltGr is the exception: Windows reports it as Ctrl+Alt
        // and layouts use it to type characters (@, €, brackets),
        // so text produced with Ctrl+Alt is reported as typed.
        if event.state == ElementState::Pressed && !is_shortcut(self.modifiers) {
            if let Some(text) = &event.text {
                // Control characters (Enter, Tab, Backspace, Escape)
                // are already represented by keys_pressed; do not put them in
                // the typed text.
                for ch in text.chars() {
                    if !ch.is_control() {
                        self.text_input.push(ch);
                    }
                }
            }
        }
    }

    /// Takes a one-frame `Input` snapshot and resets the edge events.
    ///
    /// `delta_time` is the seconds since the previous frame (not
    /// DPI-scaled). Ongoing state (mouse position, held buttons,
    /// size, scale) is preserved for the next frame.
    pub fn take_input(&mut self, delta_time: f32) -> Input {
        let mut input = Input::new(self.window_size_logical);
        input.mouse_pos = self.mouse_pos;
        input.mouse_down = self.mouse_down;
        input.mouse_pressed = self.mouse_pressed;
        input.mouse_released = self.mouse_released;
        input.scroll_delta = self.scroll_delta;
        input.keys_pressed = std::mem::take(&mut self.keys_pressed);
        input.keys_down = self.keys_down.clone();
        input.modifiers = self.modifiers;
        input.text_input = std::mem::take(&mut self.text_input);
        input.delta_time = if delta_time.is_finite() && delta_time > 0.0 {
            delta_time
        } else {
            1.0 / 60.0
        };
        input.pixels_per_point = self.pixels_per_point;

        self.mouse_pressed = [false; 3];
        self.mouse_released = [false; 3];
        self.scroll_delta = Vec2::ZERO;
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    use winit::event::DeviceId;

    #[test]
    fn physical_divided_by_scale() {
        assert_eq!(physical_to_logical(400.0, 2.0), 200.0);
        assert_eq!(physical_to_logical(400.0, 1.0), 400.0);
        assert_eq!(physical_to_logical(400.0, 0.0), 400.0); // sanitized
        assert_eq!(physical_to_logical(-50.0, 2.0), -25.0);
    }

    #[test]
    fn key_mapping_covers_core_keys() {
        assert_eq!(map_key(KeyCode::Backspace), Some(Key::Backspace));
        assert_eq!(map_key(KeyCode::ArrowLeft), Some(Key::Left));
        assert_eq!(map_key(KeyCode::Enter), Some(Key::Enter));
        assert_eq!(map_key(KeyCode::NumpadEnter), Some(Key::Enter));
        assert_eq!(map_key(KeyCode::Space), Some(Key::Space));
        assert_eq!(map_key(KeyCode::KeyA), Some(Key::A));
        assert_eq!(map_key(KeyCode::F1), None);
    }

    #[test]
    fn scroll_sign_and_units() {
        // Wheel scrolled down: winit y negative, core y positive.
        assert_eq!(
            scroll_to_core(MouseScrollDelta::LineDelta(0.0, -1.0)),
            Vec2::new(0.0, 1.0)
        );
        assert_eq!(
            scroll_to_core(MouseScrollDelta::LineDelta(0.0, 3.0)),
            Vec2::new(0.0, -3.0)
        );
        // Touchpad 48 pixels down = 2 core notches.
        assert_eq!(
            scroll_to_core(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0, -48.0
            ))),
            Vec2::new(0.0, 2.0)
        );
    }

    #[test]
    fn accumulator_edges_reset_but_state_persists() {
        let mut acc = InputAccumulator::new();
        acc.set_window_geometry(1600, 1200, 2.0);
        acc.handle_event(&WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(400.0, 200.0),
        });
        acc.handle_event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        acc.handle_event(&WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, -2.0),
            phase: winit::event::TouchPhase::Moved,
        });

        let input = acc.take_input(0.016);
        assert_eq!(input.mouse_pos, Vec2::new(200.0, 100.0));
        assert_eq!(input.window_size, Vec2::new(800.0, 600.0));
        assert_eq!(input.pixels_per_point, 2.0);
        assert!(input.mouse_pressed[0] && input.mouse_down[0]);
        assert_eq!(input.scroll_delta, Vec2::new(0.0, 2.0));

        // Next frame: edges clean, held state persists.
        let input = acc.take_input(0.016);
        assert!(!input.mouse_pressed[0]);
        assert!(input.mouse_down[0]);
        assert_eq!(input.scroll_delta, Vec2::ZERO);
        assert_eq!(input.mouse_pos, Vec2::new(200.0, 100.0));
    }

    #[test]
    fn altgr_is_text_not_shortcut() {
        let altgr = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        assert!(!is_shortcut(altgr), "Ctrl+Alt (AltGr) produces text");
        assert!(is_shortcut(Modifiers::CTRL));
        assert!(is_shortcut(Modifiers {
            super_key: true,
            ..Modifiers::NONE
        }));
        assert!(is_shortcut(Modifiers {
            ctrl: true,
            alt: true,
            super_key: true,
            ..Modifiers::NONE
        }));
        assert!(!is_shortcut(Modifiers::NONE));
        assert!(!is_shortcut(Modifiers::SHIFT));
    }

    #[test]
    fn input_is_held_until_taken() {
        // The frame loop acquires a surface texture before taking
        // input; while frames are skipped, edge events must stay
        // accumulated and be delivered exactly once afterwards.
        let mut acc = InputAccumulator::new();
        acc.handle_event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        });
        acc.handle_event(&WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button: MouseButton::Left,
        });
        acc.handle_event(&WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, -1.0),
            phase: winit::event::TouchPhase::Moved,
        });

        // Several skipped frames pass without take_input.
        let input = acc.take_input(0.016);
        assert!(input.mouse_pressed[0], "held click press is delivered");
        assert!(input.mouse_released[0], "held click release is delivered");
        assert_eq!(input.scroll_delta, Vec2::new(0.0, 1.0));

        // And only once.
        let input = acc.take_input(0.016);
        assert!(!input.mouse_pressed[0] && !input.mouse_released[0]);
        assert_eq!(input.scroll_delta, Vec2::ZERO);
    }

    #[test]
    fn resize_uses_current_scale() {
        let mut acc = InputAccumulator::new();
        // Scale changes (e.g. window moves to a HiDPI monitor), then
        // a physical resize event arrives with the new physical size.
        acc.set_window_geometry(1600, 1200, 2.0);
        acc.handle_event(&WindowEvent::Resized(PhysicalSize::new(1600, 1200)));
        let input = acc.take_input(0.016);
        assert_eq!(input.window_size, Vec2::new(800.0, 600.0));
        assert_eq!(input.pixels_per_point, 2.0);
    }
}
