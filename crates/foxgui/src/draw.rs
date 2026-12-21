//! Draw command: output core yang diproses backend renderer.
//!
//! Core tidak menggambar apa pun sendiri. Setiap frame menghasilkan
//! [`DrawData`] berisi daftar [`DrawCommand`] berurutan (painter's order:
//! perintah belakangan digambar di atas perintah sebelumnya). Backend
//! bebas menerjemahkannya ke wgpu, OpenGL, software rasterizer, atau
//! bahkan sekadar mencetaknya seperti contoh headless di `examples/`.
//!
//! ## Kontrak clipping untuk backend
//!
//! Clipping adalah *stack* dengan semantik yang sudah dihitung core:
//!
//! - Clip awal (sebelum `PushClip` pertama) adalah seluruh area gambar:
//!   rect `(0, 0)` sampai [`DrawData::window_size`]. Backend harus
//!   membatasi semua gambar ke area itu.
//! - [`DrawCommand::PushClip`] membawa rect clip **efektif**: core sudah
//!   meng-intersect-nya dengan seluruh clip induk yang aktif. Backend
//!   cukup *mengganti* clip aktif dengan rect itu (mis. scissor rect),
//!   **tanpa** meng-intersect lagi. Rect berukuran nol berarti tidak ada
//!   yang terlihat sampai `PopClip` berikutnya.
//! - [`DrawCommand::PopClip`] memulihkan clip efektif sebelumnya.
//! - Core menjamin pasangan `PushClip`/`PopClip` dalam [`DrawData`]
//!   selalu seimbang dan tidak pernah menutup clip awal.
//!
//! Karena rect yang diterbitkan adalah clip efektif yang sama dengan
//! yang dipakai hit-test core, area yang terlihat dan area yang dapat
//! diklik selalu sepakat.
//!
//! ## Kontrak koordinat, DPI, dan warna
//!
//! Semua koordinat dan ukuran di modul ini dalam **piksel logis**:
//! asal `(0, 0)` di kiri-atas area gambar, X ke kanan, Y ke bawah.
//! Core tidak pernah mengalikan koordinat dengan faktor DPI; renderer
//! mengalikan seluruh geometri (termasuk `font_size`, ketebalan garis
//! dan border, rounding, dan rect clip) dengan
//! [`DrawData::pixels_per_point`] tepat satu kali, atau memasang
//! transform skala yang setara. Koordinat boleh berada di luar area
//! gambar (mis. window yang diseret keluar); backend memotongnya ke
//! framebuffer lewat clip awal.
//!
//! Warna adalah sRGB dengan alpha lurus; lihat [`Color`] dan dokumen
//! kontrak lengkap `docs/backend-contract.md` di repository.

use crate::geometry::{Rect, Vec2};
use crate::style::Color;

/// Bentuk kursor mouse yang diminta core untuk frame ini.
///
/// Core hanya *meminta*; backend platform yang menerapkannya ke
/// kursor sistem (mis. `CursorIcon` winit). Permintaan disampaikan
/// lewat [`DrawData::mouse_cursor`] dan berlaku sampai frame
/// berikutnya menggantinya. Backend yang tidak mendukung suatu
/// bentuk boleh jatuh ke kursor bawaan.
///
/// `#[non_exhaustive]`: bentuk baru dapat ditambahkan tanpa breaking
/// change; backend wajib menyediakan lengan wildcard `_`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum MouseCursor {
    /// Kursor panah bawaan.
    #[default]
    Default,
    /// Kursor teks (I-beam) di atas field input teks.
    Text,
    /// Panah dua arah horizontal (resize tepi kanan/kiri).
    ResizeHorizontal,
    /// Panah dua arah vertikal (resize tepi bawah/atas).
    ResizeVertical,
    /// Panah dua arah diagonal (resize sudut kanan-bawah).
    ResizeDiagonal,
}

/// Satu perintah gambar primitif.
///
/// `#[non_exhaustive]`: varian baru (mis. gambar/texture) dapat
/// ditambahkan tanpa breaking change. Backend yang `match` enum ini
/// **wajib** menyediakan lengan wildcard `_` dan mengabaikan perintah
/// yang tidak dikenalnya, bukan panic.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DrawCommand {
    /// Rect terisi warna, dengan sudut membulat sebesar `rounding`
    /// (`0.0` = sudut siku). Border digambar bila `border_width > 0.0`.
    ///
    /// Semantik yang wajib dipenuhi backend:
    ///
    /// - Isian dan border seluruhnya berada **di dalam** `rect`;
    ///   border tidak memperluas rect (layout dan hit-test memakai
    ///   `rect` apa adanya). Border adalah cincin di tepi dalam rect
    ///   setebal `border_width`, mengikuti lengkung sudut.
    /// - `rounding` adalah radius sudut, di-clamp backend ke
    ///   `0.0..=min(lebar, tinggi) / 2`. Nilai negatif/NaN berarti `0.0`.
    /// - `border_width` di-clamp backend ke `min(lebar, tinggi) / 2`;
    ///   nilai tidak positif/NaN berarti tanpa border.
    /// - Rect berukuran nol atau negatif tidak menggambar apa pun.
    Rect {
        /// Area rect.
        rect: Rect,
        /// Warna isian.
        color: Color,
        /// Radius sudut membulat.
        rounding: f32,
        /// Ketebalan border; `0.0` = tanpa border.
        border_width: f32,
        /// Warna border (diabaikan bila `border_width == 0.0`).
        border_color: Color,
    },
    /// Lingkaran terisi warna (mis. grab slider).
    /// Radius negatif/NaN berarti tidak menggambar apa pun.
    Circle {
        /// Titik tengah.
        center: Vec2,
        /// Jari-jari.
        radius: f32,
        /// Warna isian.
        color: Color,
    },
    /// Garis lurus dari `from` ke `to`.
    ///
    /// `width` adalah ketebalan tegak lurus arah garis, berpusat pada
    /// segmen `from`–`to`. Ujungnya rata (*butt cap*): garis tidak
    /// memanjang melewati titik ujungnya, dan segmen terpisah tidak
    /// disambung (join) oleh backend. `width` tidak positif/NaN
    /// berarti tidak menggambar apa pun.
    Line {
        /// Titik awal.
        from: Vec2,
        /// Titik akhir.
        to: Vec2,
        /// Warna garis.
        color: Color,
        /// Ketebalan garis.
        width: f32,
    },
    /// Teks satu baris pada posisi kiri-atas `pos`.
    ///
    /// `pos` adalah sudut kiri-atas **kotak baris** teks: `pos.x`
    /// adalah titik awal advance (pena) karakter pertama, dan `pos.y`
    /// adalah tepi atas kotak baris yang tingginya sama dengan hasil
    /// pengukuran teks core (lihat [`crate::TextMeasurer`]). Backend
    /// menempatkan baseline di dalam kotak itu menurut ascent font-nya,
    /// sehingga teks yang digambar menempati kotak yang sama dengan
    /// yang dialokasikan layout.
    ///
    /// `font_size` adalah ukuran em dalam piksel logis. Backend
    /// bertanggung jawab atas font sebenarnya (family/weight adalah
    /// pilihan backend; core belum menentukan identitas font), shaping,
    /// dan glyph yang hilang — teks tidak boleh membuat backend panic,
    /// termasuk karakter kontrol/newline (core tidak memecah baris).
    Text {
        /// Sudut kiri-atas kotak baris teks.
        pos: Vec2,
        /// String yang digambar.
        text: String,
        /// Warna teks.
        color: Color,
        /// Ukuran em font yang diminta dalam piksel logis.
        font_size: f32,
    },
    /// Mulai membatasi gambar berikutnya ke dalam `rect`.
    ///
    /// `rect` adalah clip **efektif** yang sudah di-intersect core
    /// dengan seluruh clip induknya; backend mengganti clip aktif
    /// dengannya apa adanya (tanpa intersect tambahan) dan memulihkan
    /// clip sebelumnya pada [`DrawCommand::PopClip`]. Lihat kontrak
    /// clipping di dokumentasi modul.
    PushClip {
        /// Area clip efektif.
        rect: Rect,
    },
    /// Akhiri clipping terakhir yang dibuka [`DrawCommand::PushClip`],
    /// memulihkan clip efektif sebelumnya.
    PopClip,
}

/// Daftar draw command satu frame, dalam urutan gambar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawList {
    commands: Vec<DrawCommand>,
}

impl DrawList {
    /// Draw list kosong.
    pub fn new() -> Self {
        Self::default()
    }

    /// Menambahkan satu perintah ke akhir daftar.
    pub fn push(&mut self, command: DrawCommand) {
        self.commands.push(command);
    }

    /// Semua perintah, dalam urutan gambar.
    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    /// Jumlah perintah.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Apakah daftar kosong.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Mengosongkan daftar (dipakai ulang antar-frame).
    pub fn clear(&mut self) {
        self.commands.clear();
    }

    /// Ringkasan jumlah perintah per jenis, berguna untuk contoh
    /// headless dan debugging backend.
    pub fn summary(&self) -> DrawSummary {
        let mut summary = DrawSummary::default();
        for command in &self.commands {
            match command {
                DrawCommand::Rect { .. } => summary.rects += 1,
                DrawCommand::Circle { .. } => summary.circles += 1,
                DrawCommand::Line { .. } => summary.lines += 1,
                DrawCommand::Text { .. } => summary.texts += 1,
                DrawCommand::PushClip { .. } => summary.push_clips += 1,
                DrawCommand::PopClip => summary.pop_clips += 1,
            }
        }
        summary
    }
}

impl IntoIterator for DrawList {
    type Item = DrawCommand;
    type IntoIter = std::vec::IntoIter<DrawCommand>;
    fn into_iter(self) -> Self::IntoIter {
        self.commands.into_iter()
    }
}

/// Hitungan perintah per jenis dari [`DrawList::summary`].
///
/// `#[non_exhaustive]`: field hitungan baru dapat ditambahkan mengikuti
/// varian [`DrawCommand`] baru. Baca field yang Anda butuhkan; jangan
/// mengonstruksi struct ini dengan literal di luar crate ini.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DrawSummary {
    /// Jumlah rect.
    pub rects: usize,
    /// Jumlah lingkaran.
    pub circles: usize,
    /// Jumlah garis.
    pub lines: usize,
    /// Jumlah teks.
    pub texts: usize,
    /// Jumlah `PushClip`.
    pub push_clips: usize,
    /// Jumlah `PopClip`.
    pub pop_clips: usize,
}

impl std::fmt::Display for DrawSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "rect={}, circle={}, line={}, text={}, push_clip={}, pop_clip={}",
            self.rects, self.circles, self.lines, self.texts, self.push_clips, self.pop_clips
        )
    }
}

/// Hasil akhir satu frame dari [`crate::FoxGui::end_frame`],
/// siap diserahkan ke backend renderer.
///
/// `#[non_exhaustive]`: field baru dapat ditambahkan tanpa breaking
/// change. `DrawData` hanya diproduksi core; backend membacanya.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DrawData {
    /// Daftar perintah gambar frame ini, dalam urutan gambar
    /// (painter's order: belakangan di atas). Backend tidak boleh
    /// mengurutkan ulang perintah dengan cara yang mengubah hasil,
    /// termasuk melintasi perubahan clip.
    pub draw_list: DrawList,
    /// Ukuran area gambar frame ini dalam piksel logis
    /// (dari [`crate::Input::window_size`]).
    pub window_size: Vec2,
    /// Faktor skala DPI frame ini (dari
    /// [`crate::Input::pixels_per_point`], sudah disanitasi core):
    /// piksel fisik per piksel logis. Renderer mengalikan seluruh
    /// geometri logis dengan nilai ini tepat satu kali untuk
    /// mendapatkan piksel fisik framebuffer.
    pub pixels_per_point: f32,
    /// Bentuk kursor mouse yang diminta core frame ini (mis. panah
    /// resize di tepi window, I-beam di atas input teks). Backend
    /// platform menerapkannya setelah `end_frame`; lihat
    /// [`MouseCursor`].
    pub mouse_cursor: MouseCursor,
}

impl DrawData {
    /// Semua perintah gambar, dalam urutan gambar.
    pub fn commands(&self) -> &[DrawCommand] {
        self.draw_list.commands()
    }

    /// Jumlah perintah gambar.
    pub fn len(&self) -> usize {
        self.draw_list.len()
    }

    /// Apakah tidak ada yang perlu digambar.
    pub fn is_empty(&self) -> bool {
        self.draw_list.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_each_kind() {
        let mut list = DrawList::new();
        list.push(DrawCommand::PushClip {
            rect: Rect::from_xywh(0.0, 0.0, 100.0, 100.0),
        });
        list.push(DrawCommand::Rect {
            rect: Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
            color: Color::WHITE,
            rounding: 0.0,
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        });
        list.push(DrawCommand::Text {
            pos: Vec2::ZERO,
            text: "halo".to_string(),
            color: Color::WHITE,
            font_size: 16.0,
        });
        list.push(DrawCommand::PopClip);
        let summary = list.summary();
        assert_eq!(summary.rects, 1);
        assert_eq!(summary.texts, 1);
        assert_eq!(summary.push_clips, summary.pop_clips);
        assert_eq!(list.len(), 4);
    }
}
