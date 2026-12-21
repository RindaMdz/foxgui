//! Mesin layout sederhana berbasis kursor.
//!
//! Layout adalah tumpukan (stack) *frame layout*. Setiap frame memiliki
//! kursor: titik tempat widget berikutnya diletakkan. Frame vertikal
//! menggeser kursor ke bawah setelah setiap widget; frame horizontal
//! menggesernya ke kanan dan mengingat tinggi baris terbesar, lalu saat
//! ditutup menggeser kursor induk ke bawah sejauh tinggi baris itu.
//!
//! Ini sengaja jauh lebih sederhana daripada layout engine penuh
//! (flexbox/grid). Untuk MVP, kursor + spacing sudah cukup dan mudah
//! diprediksi; layout yang lebih kaya dapat ditambahkan di atas fondasi ini.

use crate::geometry::{Rect, Vec2};

/// Arah penataan widget dalam satu frame layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Vertical,
    Horizontal,
}

/// Satu tingkat layout (akar layar, isi window, atau baris horizontal).
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayoutFrame {
    pub direction: Direction,
    /// Titik tempat widget berikutnya diletakkan.
    pub cursor: Vec2,
    /// X awal baris/kolom, untuk kembali saat baris horizontal selesai.
    pub start_x: f32,
    /// Y awal frame, untuk menghitung tinggi konten saat frame ditutup.
    pub start_y: f32,
    /// Lebar yang tersedia untuk konten frame ini.
    pub available_width: f32,
    /// Tinggi widget tertinggi pada baris horizontal saat ini.
    pub row_height: f32,
    /// Lebar widget terlebar yang dialokasikan frame ini. Dipakai
    /// kolom vertikal di dalam baris horizontal agar lebar yang
    /// dikonsumsinya adalah lebar kontennya, bukan seluruh lebar
    /// tersedia (temuan S5 review arsitektur).
    pub max_content_width: f32,
}

impl LayoutFrame {
    pub fn new(direction: Direction, cursor: Vec2, available_width: f32) -> Self {
        Self {
            direction,
            cursor,
            start_x: cursor.x,
            start_y: cursor.y,
            available_width,
            row_height: 0.0,
            max_content_width: 0.0,
        }
    }

    /// Mengalokasikan area sebesar `size` untuk widget berikutnya,
    /// menggeser kursor sesuai arah dan `spacing`, dan mengembalikan
    /// rect yang dialokasikan.
    pub fn allocate(&mut self, size: Vec2, spacing: Vec2) -> Rect {
        let rect = Rect::new(self.cursor, size);
        self.max_content_width = self.max_content_width.max(size.x);
        match self.direction {
            Direction::Vertical => {
                self.cursor.y += size.y + spacing.y;
            }
            Direction::Horizontal => {
                self.cursor.x += size.x + spacing.x;
                self.row_height = self.row_height.max(size.y);
            }
        }
        rect
    }

    /// Lebar tersisa dari kursor sampai tepi kanan frame.
    pub fn remaining_width(&self) -> f32 {
        let used = self.cursor.x - self.start_x;
        (self.available_width - used).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_layout_stacks_downwards() {
        let mut frame = LayoutFrame::new(Direction::Vertical, Vec2::new(0.0, 0.0), 200.0);
        let spacing = Vec2::new(8.0, 6.0);
        let a = frame.allocate(Vec2::new(50.0, 20.0), spacing);
        let b = frame.allocate(Vec2::new(50.0, 20.0), spacing);
        assert_eq!(a.min, Vec2::new(0.0, 0.0));
        assert_eq!(b.min, Vec2::new(0.0, 26.0));
    }

    #[test]
    fn horizontal_layout_places_side_by_side() {
        let mut frame = LayoutFrame::new(Direction::Horizontal, Vec2::new(10.0, 5.0), 200.0);
        let spacing = Vec2::new(8.0, 6.0);
        let a = frame.allocate(Vec2::new(50.0, 20.0), spacing);
        let b = frame.allocate(Vec2::new(30.0, 24.0), spacing);
        assert_eq!(a.min, Vec2::new(10.0, 5.0));
        assert_eq!(b.min, Vec2::new(68.0, 5.0));
        assert_eq!(frame.row_height, 24.0);
        assert_eq!(frame.remaining_width(), 200.0 - (68.0 + 30.0 + 8.0 - 10.0));
    }
}
