//! Integrasi platform winit: event OS → [`foxgui::Input`].
//!
//! Mengikuti kontrak `docs/backend-contract.md` butir 2 dan 7:
//! koordinat fisik event **dibagi** `pixels_per_point` menjadi
//! piksel logis sebelum masuk `Input`; scroll dan delta time tidak
//! diskalakan; `scroll_delta.y` positif berarti gulir ke bawah.
//!
//! [`InputAccumulator`] mengumpulkan event di antara dua frame,
//! lalu [`InputAccumulator::take_input`] menyerahkannya sebagai
//! snapshot satu frame dan mereset event edge (tekan/lepas, scroll,
//! teks, tombol baru) sambil mempertahankan keadaan berkelanjutan
//! (posisi mouse, tombol ditahan, ukuran, skala).

use foxgui::{Input, Key, Vec2};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

/// Konversi koordinat fisik platform menjadi piksel logis core.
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

/// Pemetaan tombol fisik winit ke tombol yang dikenali core.
/// `None` berarti core belum mengenal tombol itu dan event-nya
/// diabaikan untuk keperluan `keys_pressed`/`keys_down` (karakter
/// yang diketik tetap masuk lewat `text_input`).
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
        _ => return None,
    })
}

/// Konversi delta scroll winit ke satuan core (notch/baris,
/// `y` positif = gulir ke bawah).
///
/// winit melaporkan arah sebaliknya (positif = konten bergerak
/// turun/kanan, yaitu roda digulir ke atas), jadi tandanya dibalik.
/// Delta piksel (touchpad) dibagi 24: 24 piksel setara satu notch,
/// yang di core menggeser konten window 24 piksel logis — sehingga
/// guliran touchpad terasa 1:1 dengan gerakan jari.
pub fn scroll_to_core(delta: MouseScrollDelta) -> Vec2 {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => Vec2::new(-x, -y),
        MouseScrollDelta::PixelDelta(pos) => {
            Vec2::new(-(pos.x as f32) / 24.0, -(pos.y as f32) / 24.0)
        }
    }
}

fn mouse_index(button: MouseButton) -> Option<usize> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Right => Some(1),
        MouseButton::Middle => Some(2),
        _ => None,
    }
}

/// Pengumpul event winit di antara frame.
///
/// Satu instance per window. Panggil
/// [`InputAccumulator::handle_event`] untuk tiap `WindowEvent`,
/// jaga ukuran/skala tetap mutakhir lewat
/// [`InputAccumulator::set_window_geometry`] (atau biarkan event
/// resize/scale yang mengisinya), lalu ambil snapshot per frame
/// dengan [`InputAccumulator::take_input`].
#[derive(Debug, Clone)]
pub struct InputAccumulator {
    mouse_pos: Vec2,
    mouse_down: [bool; 3],
    mouse_pressed: [bool; 3],
    mouse_released: [bool; 3],
    scroll_delta: Vec2,
    keys_pressed: Vec<Key>,
    keys_down: Vec<Key>,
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
    /// Akumulator kosong: mouse di luar area, skala 1.0.
    pub fn new() -> Self {
        Self {
            mouse_pos: Vec2::new(-1.0, -1.0),
            mouse_down: [false; 3],
            mouse_pressed: [false; 3],
            mouse_released: [false; 3],
            scroll_delta: Vec2::ZERO,
            keys_pressed: Vec::new(),
            keys_down: Vec::new(),
            text_input: String::new(),
            window_size_logical: Vec2::new(800.0, 600.0),
            pixels_per_point: 1.0,
        }
    }

    /// Faktor skala DPI saat ini.
    pub fn pixels_per_point(&self) -> f32 {
        self.pixels_per_point
    }

    /// Memutakhirkan geometri window dari sumber kebenaran platform:
    /// ukuran fisik area gambar dan faktor skala. Ukuran logis
    /// diturunkan dengan membagi ukuran fisik oleh skala.
    pub fn set_window_geometry(&mut self, physical_width: u32, physical_height: u32, scale: f32) {
        self.pixels_per_point = sanitize_scale(scale);
        self.window_size_logical = Vec2::new(
            physical_width as f32 / self.pixels_per_point,
            physical_height as f32 / self.pixels_per_point,
        );
    }

    /// Memproses satu event window winit.
    ///
    /// Event yang tidak relevan untuk core (redraw, tema, dsb.)
    /// diabaikan. Mengembalikan `true` bila event memengaruhi input
    /// GUI (berguna untuk memutuskan redraw).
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
                // Di luar area gambar: tidak ada hover.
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
                // Ukuran logis dipertahankan; ukuran fisik baru akan
                // datang lewat Resized / set_window_geometry.
                self.pixels_per_point = sanitize_scale(*scale_factor as f32);
                true
            }
            WindowEvent::Focused(false) => {
                // Hindari tombol "macet ditahan" saat fokus hilang di
                // tengah drag/ketik.
                self.mouse_down = [false; 3];
                self.keys_down.clear();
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
                        // Repeat ikut dicatat sebagai pressed agar
                        // Backspace/panah berulang saat ditahan.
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
        if event.state == ElementState::Pressed {
            if let Some(text) = &event.text {
                // Karakter kontrol (Enter, Tab, Backspace, Escape)
                // sudah diwakili keys_pressed; jangan masukkan ke
                // teks yang diketik.
                for ch in text.chars() {
                    if !ch.is_control() {
                        self.text_input.push(ch);
                    }
                }
            }
        }
    }

    /// Mengambil snapshot `Input` satu frame dan mereset event edge.
    ///
    /// `delta_time` adalah detik sejak frame sebelumnya (tidak
    /// diskalakan DPI). Keadaan berkelanjutan (posisi mouse, tombol
    /// ditahan, ukuran, skala) dipertahankan untuk frame berikutnya.
    pub fn take_input(&mut self, delta_time: f32) -> Input {
        let mut input = Input::new(self.window_size_logical);
        input.mouse_pos = self.mouse_pos;
        input.mouse_down = self.mouse_down;
        input.mouse_pressed = self.mouse_pressed;
        input.mouse_released = self.mouse_released;
        input.scroll_delta = self.scroll_delta;
        input.keys_pressed = std::mem::take(&mut self.keys_pressed);
        input.keys_down = self.keys_down.clone();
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
        assert_eq!(physical_to_logical(400.0, 0.0), 400.0); // sanitasi
        assert_eq!(physical_to_logical(-50.0, 2.0), -25.0);
    }

    #[test]
    fn key_mapping_covers_core_keys() {
        assert_eq!(map_key(KeyCode::Backspace), Some(Key::Backspace));
        assert_eq!(map_key(KeyCode::ArrowLeft), Some(Key::Left));
        assert_eq!(map_key(KeyCode::Enter), Some(Key::Enter));
        assert_eq!(map_key(KeyCode::NumpadEnter), Some(Key::Enter));
        assert_eq!(map_key(KeyCode::Space), Some(Key::Space));
        assert_eq!(map_key(KeyCode::KeyA), None);
        assert_eq!(map_key(KeyCode::F1), None);
    }

    #[test]
    fn scroll_sign_and_units() {
        // Roda digulir ke bawah: winit y negatif, core y positif.
        assert_eq!(
            scroll_to_core(MouseScrollDelta::LineDelta(0.0, -1.0)),
            Vec2::new(0.0, 1.0)
        );
        assert_eq!(
            scroll_to_core(MouseScrollDelta::LineDelta(0.0, 3.0)),
            Vec2::new(0.0, -3.0)
        );
        // Touchpad 48 piksel ke bawah = 2 notch core.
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

        // Frame berikutnya: edge bersih, keadaan ditahan bertahan.
        let input = acc.take_input(0.016);
        assert!(!input.mouse_pressed[0]);
        assert!(input.mouse_down[0]);
        assert_eq!(input.scroll_delta, Vec2::ZERO);
        assert_eq!(input.mouse_pos, Vec2::new(200.0, 100.0));
    }

    #[test]
    fn resize_uses_current_scale() {
        let mut acc = InputAccumulator::new();
        // Skala berubah (mis. window pindah ke monitor HiDPI), lalu
        // event resize fisik datang dengan ukuran fisik baru.
        acc.set_window_geometry(1600, 1200, 2.0);
        acc.handle_event(&WindowEvent::Resized(PhysicalSize::new(1600, 1200)));
        let input = acc.take_input(0.016);
        assert_eq!(input.window_size, Vec2::new(800.0, 600.0));
        assert_eq!(input.pixels_per_point, 2.0);
    }
}
