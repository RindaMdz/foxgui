//! Input satu frame yang diserahkan platform/backend ke core.
//!
//! Core FoxGui tidak tahu apa-apa tentang winit, SDL, atau sistem operasi.
//! Backend menerjemahkan event platform menjadi [`Input`], lalu
//! menyerahkannya ke [`crate::FoxGui::begin_frame`]. Desain ini membuat
//! core mudah diuji: test cukup menyusun `Input` secara manual.

use crate::geometry::Vec2;

/// Tombol mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    /// Tombol kiri (utama).
    Left,
    /// Tombol kanan.
    Right,
    /// Tombol tengah / roda.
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

/// Tombol keyboard dasar yang dikenali core.
///
/// Daftar ini sengaja kecil untuk MVP; backend dapat memetakan tombol
/// platform ke varian terdekat, dan karakter yang benar-benar diketik
/// pengguna diserahkan lewat [`Input::text_input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Backspace: hapus karakter sebelum kursor.
    Backspace,
    /// Delete: hapus karakter sesudah kursor.
    Delete,
    /// Panah kiri.
    Left,
    /// Panah kanan.
    Right,
    /// Panah atas.
    Up,
    /// Panah bawah.
    Down,
    /// Home: awal baris.
    Home,
    /// End: akhir baris.
    End,
    /// Enter / Return.
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Spasi.
    Space,
}

/// Snapshot input untuk satu frame.
///
/// - `mouse_pressed` / `mouse_released` adalah event *edge* pada frame ini.
/// - `mouse_down` adalah keadaan tombol saat ini (ditahan).
/// - `scroll_delta.y` positif berarti pengguna menggulir ke bawah
///   (konten bergerak naik), mengikuti konvensi roda mouse umum.
/// - `text_input` berisi karakter yang diketik pada frame ini
///   (sudah memperhitungkan layout keyboard oleh platform).
#[derive(Debug, Clone)]
pub struct Input {
    /// Posisi mouse dalam piksel logis, asal kiri-atas.
    pub mouse_pos: Vec2,
    /// Tombol yang sedang ditahan: `[kiri, kanan, tengah]`.
    pub mouse_down: [bool; 3],
    /// Tombol yang baru ditekan pada frame ini.
    pub mouse_pressed: [bool; 3],
    /// Tombol yang baru dilepas pada frame ini.
    pub mouse_released: [bool; 3],
    /// Delta gulir frame ini. `y` positif = gulir ke bawah.
    pub scroll_delta: Vec2,
    /// Tombol keyboard yang baru ditekan pada frame ini.
    pub keys_pressed: Vec<Key>,
    /// Tombol keyboard yang sedang ditahan.
    pub keys_down: Vec<Key>,
    /// Karakter teks yang diketik pada frame ini.
    pub text_input: String,
    /// Durasi frame sebelumnya dalam detik.
    pub delta_time: f32,
    /// Ukuran area gambar (window/framebuffer logis) dalam piksel.
    pub window_size: Vec2,
}

impl Default for Input {
    fn default() -> Self {
        Self::new(Vec2::new(800.0, 600.0))
    }
}

impl Input {
    /// Input kosong untuk area gambar berukuran `window_size`.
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
            delta_time: 1.0 / 60.0,
            window_size,
        }
    }

    /// Apakah tombol mouse sedang ditahan.
    pub fn is_mouse_down(&self, button: MouseButton) -> bool {
        self.mouse_down[button.index()]
    }

    /// Apakah tombol mouse baru ditekan pada frame ini.
    pub fn is_mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse_pressed[button.index()]
    }

    /// Apakah tombol mouse baru dilepas pada frame ini.
    pub fn is_mouse_released(&self, button: MouseButton) -> bool {
        self.mouse_released[button.index()]
    }

    /// Apakah tombol keyboard baru ditekan pada frame ini.
    pub fn is_key_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    /// Apakah tombol keyboard sedang ditahan.
    pub fn is_key_down(&self, key: Key) -> bool {
        self.keys_down.contains(&key)
    }

    /// Mengembalikan input yang sama dengan posisi mouse tertentu.
    /// Berguna untuk backend dan test: `Input::default().with_mouse_pos(pos)`.
    pub fn with_mouse_pos(mut self, pos: Vec2) -> Self {
        self.mouse_pos = pos;
        self
    }

    /// Mengembalikan input yang sama dengan delta scroll tertentu.
    pub fn with_scroll_delta(mut self, delta: Vec2) -> Self {
        self.scroll_delta = delta;
        self
    }

    /// Mengembalikan input yang sama dengan teks yang diketik tertentu.
    pub fn with_text_input(mut self, text: impl Into<String>) -> Self {
        self.text_input = text.into();
        self
    }

    /// Mengembalikan input yang sama dengan satu tombol keyboard
    /// yang baru ditekan.
    pub fn with_key_pressed(mut self, key: Key) -> Self {
        self.keys_pressed.push(key);
        self
    }

    /// Menandai tombol mouse sebagai ditekan pada frame ini
    /// (juga mengeset keadaan ditahan). Berguna untuk backend dan test.
    pub fn press_mouse(&mut self, button: MouseButton) {
        self.mouse_pressed[button.index()] = true;
        self.mouse_down[button.index()] = true;
    }

    /// Menandai tombol mouse sebagai dilepas pada frame ini.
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
