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

use crate::geometry::{Rect, Vec2};
use crate::style::Color;

/// Satu perintah gambar primitif.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    /// Rect terisi warna, dengan sudut membulat sebesar `rounding`
    /// (`0.0` = sudut siku). Border digambar bila `border_width > 0.0`.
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
    Circle {
        /// Titik tengah.
        center: Vec2,
        /// Jari-jari.
        radius: f32,
        /// Warna isian.
        color: Color,
    },
    /// Garis lurus.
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
    /// Teks pada posisi kiri-atas `pos`.
    ///
    /// Backend bertanggung jawab atas font sebenarnya; core hanya
    /// menentukan string, posisi, warna, dan ukuran font yang diminta.
    Text {
        /// Posisi kiri-atas teks.
        pos: Vec2,
        /// String yang digambar.
        text: String,
        /// Warna teks.
        color: Color,
        /// Ukuran font yang diminta dalam piksel logis.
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct DrawData {
    /// Daftar perintah gambar frame ini.
    pub draw_list: DrawList,
    /// Ukuran area gambar frame ini (dari [`crate::Input::window_size`]).
    pub window_size: Vec2,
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
