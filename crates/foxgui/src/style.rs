//! Gaya visual: warna, ukuran font, spacing, rounding, dan border.
//!
//! [`Style`] adalah data biasa yang dimiliki [`crate::FoxGui`]; pengguna
//! dapat mengubahnya kapan saja lewat `gui.style_mut()` dan perubahan
//! berlaku mulai widget berikutnya yang digambar.

use crate::geometry::Vec2;

/// Warna RGBA 8-bit per kanal, dalam ruang warna **sRGB** dengan
/// alpha **lurus** (straight, bukan premultiplied).
///
/// Artinya: kanal `r`/`g`/`b` adalah nilai ter-encode sRGB seperti
/// warna web/CSS, dan tidak dikalikan alpha. Backend yang merender ke
/// target sRGB dapat memakainya apa adanya; backend dengan pipeline
/// linear harus mengonversi RGB ke linear (lihat
/// [`Color::to_linear_f32_array`]) dan membiarkan alpha apa adanya.
/// Blending yang diharapkan adalah src-alpha standar
/// (`src.rgb * src.a + dst.rgb * (1 - src.a)`) dalam urutan gambar.
/// Kontrak lengkapnya ada di `docs/backend-contract.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Kanal merah.
    pub r: u8,
    /// Kanal hijau.
    pub g: u8,
    /// Kanal biru.
    pub b: u8,
    /// Kanal alpha (255 = opak).
    pub a: u8,
}

impl Color {
    /// Warna transparan penuh.
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    /// Putih opak.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Hitam opak.
    pub const BLACK: Self = Self::rgb(0, 0, 0);

    /// Membuat warna RGB opak.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Membuat warna RGBA.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Representasi `[r, g, b, a]` sebagai float `0.0..=1.0`.
    ///
    /// RGB tetap **ter-encode sRGB** (tanpa konversi gamma) dan alpha
    /// lurus, persis seperti nilai kanal asalnya. Untuk pipeline
    /// linear gunakan [`Color::to_linear_f32_array`].
    pub fn to_f32_array(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Representasi `[r, g, b, a]` float dengan RGB dikonversi dari
    /// sRGB ke **linear** (fungsi transfer sRGB standar), alpha lurus
    /// apa adanya di `0.0..=1.0`.
    ///
    /// Ini bentuk yang dibutuhkan backend GPU dengan framebuffer
    /// linear/sRGB: warna di-blend dalam ruang linear, lalu perangkat
    /// meng-encode hasilnya kembali ke sRGB saat menampilkan.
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

/// Palet warna widget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Warna teks utama.
    pub text: Color,
    /// Latar window/panel.
    pub window_bg: Color,
    /// Latar title bar window.
    pub title_bg: Color,
    /// Latar tombol normal.
    pub button: Color,
    /// Latar tombol saat hover.
    pub button_hovered: Color,
    /// Latar tombol saat ditekan.
    pub button_active: Color,
    /// Latar field (checkbox, slider track, input teks).
    pub frame_bg: Color,
    /// Latar field saat hover.
    pub frame_hovered: Color,
    /// Warna aksen: tanda centang, grab slider, kursor teks.
    pub accent: Color,
    /// Warna garis pemisah.
    pub separator: Color,
    /// Warna border window dan field.
    pub border: Color,
}

impl Default for Colors {
    fn default() -> Self {
        // Tema gelap yang netral dan mudah dibaca.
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
        }
    }
}

/// Seluruh parameter gaya visual FoxGui.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Palet warna.
    pub colors: Colors,
    /// Ukuran font dalam piksel logis.
    pub font_size: f32,
    /// Jarak antar-widget: `x` horizontal, `y` vertikal.
    pub item_spacing: Vec2,
    /// Padding di dalam window (antara tepi window dan konten).
    pub window_padding: Vec2,
    /// Padding di dalam frame widget (mis. tombol).
    pub frame_padding: Vec2,
    /// Radius sudut membulat untuk rect widget dan window.
    pub rounding: f32,
    /// Ketebalan border; `0.0` berarti tanpa border.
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
    /// Tinggi satu baris frame widget (teks + padding vertikal).
    pub fn frame_height(&self) -> f32 {
        self.font_size + self.frame_padding.y * 2.0
    }

    /// Menyanitasi nilai numerik style di tempat: nilai tidak
    /// berhingga atau negatif menjadi nilai aman terdekat
    /// (`font_size` minimal 1, sisanya minimal 0). Dipanggil core di
    /// `begin_frame`, sehingga style yang diubah pengguna lewat
    /// field publik tidak dapat menghasilkan geometri negatif/NaN
    /// yang membingungkan (temuan S5 review arsitektur).
    pub(crate) fn sanitize(&mut self) {
        fn non_negative(value: f32) -> f32 {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        }
        self.font_size = if self.font_size.is_finite() {
            self.font_size.max(1.0)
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
