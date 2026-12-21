//! Pengukuran teks: titik suntik metrik font untuk backend.
//!
//! Core FoxGui tidak memiliki font. Layout widget membutuhkan ukuran
//! teks, jadi pengukuran diabstraksikan di balik trait [`TextMeasurer`]:
//!
//! - Secara bawaan, [`FoxGui`](crate::FoxGui) memakai
//!   [`ApproxTextMeasurer`] — perkiraan deterministik `0.6 * font_size`
//!   per karakter (`0.35` untuk spasi) dengan tinggi `font_size`. Ini
//!   cukup untuk layout MVP dan test headless, tetapi **tidak akurat**
//!   untuk font nyata.
//! - Backend yang memiliki font/atlas memasang measurer-nya sendiri
//!   lewat [`FoxGui::set_text_measurer`](crate::FoxGui::set_text_measurer).
//!   Sejak saat itu seluruh widget (label, button, checkbox, slider,
//!   input teks) memakai metrik tersebut untuk layout, tanpa perubahan
//!   API widget.
//!
//! ## Kontrak hasil pengukuran
//!
//! `measure(text, font_size)` mengembalikan [`Vec2`] dalam piksel logis:
//!
//! - `x` adalah *advance width*: jarak horizontal dari awal teks sampai
//!   posisi pena setelah karakter terakhir. Inilah lebar yang dipakai
//!   layout, jadi harus sama dengan lebar yang benar-benar digambar
//!   backend untuk string dan `font_size` yang sama.
//! - `y` adalah tinggi kotak baris (*line box*): jarak dari tepi atas
//!   yang ditunjuk [`DrawCommand::Text::pos`](crate::DrawCommand::Text)
//!   sampai tepi bawah baris. Backend menempatkan baseline di dalam
//!   kotak ini menurut ascent font-nya (lihat `docs/backend-contract.md`).
//! - Teks adalah satu baris. Core tidak melakukan wrapping, shaping,
//!   atau penataan RTL; itu tanggung jawab measurer/backend yang
//!   memasangnya. Measurer yang melakukan shaping harus mengembalikan
//!   advance hasil shaping, dan backend menggambar hasil shaping yang
//!   sama, agar layout dan gambar sepakat.
//!
//! Core mensanitasi hasil measurer sebelum memakainya: lebar/tinggi
//! yang tidak berhingga atau negatif tidak pernah masuk layout (lebar
//! menjadi `0.0`, tinggi menjadi `font_size`). Measurer yang benar
//! tidak akan memicu sanitasi ini; ia ada agar measurer yang buggy
//! tidak meracuni geometri seluruh UI.

use crate::geometry::Vec2;

/// Kemampuan mengukur teks pada ukuran font tertentu.
///
/// Implementasikan trait ini di backend font Anda, lalu pasang dengan
/// [`FoxGui::set_text_measurer`](crate::FoxGui::set_text_measurer).
/// Closure `Fn(&str, f32) -> Vec2` juga otomatis memenuhi trait ini,
/// sehingga pemasangan sederhana tidak butuh tipe baru:
///
/// ```rust
/// use foxgui::{FoxGui, Vec2};
///
/// let mut gui = FoxGui::new();
/// // Setiap karakter selebar setengah ukuran font, tinggi = font_size.
/// gui.set_text_measurer(|text: &str, font_size: f32| {
///     Vec2::new(text.chars().count() as f32 * font_size * 0.5, font_size)
/// });
/// assert_eq!(gui.measure_text("halo").x, 32.0);
/// ```
pub trait TextMeasurer {
    /// Mengukur `text` pada `font_size` (piksel logis).
    ///
    /// Kembalikan advance width di `x` dan tinggi kotak baris di `y`,
    /// keduanya dalam piksel logis. Lihat kontrak di dokumentasi modul.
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

/// Measurer bawaan core: perkiraan deterministik tanpa font.
///
/// Lebar `0.6 * font_size` per karakter dan `0.35 * font_size` untuk
/// spasi; tinggi sama dengan `font_size`. Ini placeholder yang jujur
/// sampai backend memasang metrik font sebenarnya — jangan
/// mengandalkan lebarnya untuk keselarasan piksel-sempurna.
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

/// Mensanitasi `font_size` sebelum diserahkan ke measurer dan widget:
/// nilai tidak berhingga atau tidak positif menjadi `0.0`, sehingga
/// tidak ada geometri NaN/negatif yang lahir dari style yang salah.
pub(crate) fn sanitize_font_size(font_size: f32) -> f32 {
    if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        0.0
    }
}

/// Mensanitasi hasil measurer: lebar tidak valid menjadi `0.0`, tinggi
/// tidak valid menjadi `font_size` (yang sudah disanitasi).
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
        // 4 karakter * 0.6 * 16 = 38.4; spasi 0.35 * 16 = 5.6.
        assert_eq!(measurer.measure("halo", 16.0), Vec2::new(38.4, 16.0));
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
