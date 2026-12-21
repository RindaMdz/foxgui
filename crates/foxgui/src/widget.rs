//! Trait [`Widget`] untuk widget yang dapat dipakai ulang / kustom.
//!
//! Widget bawaan tersedia sebagai method langsung pada
//! [`crate::FoxGui`] (`gui.button(...)`, `gui.label(...)`, dst.) karena
//! bentuk itu paling ergonomis untuk immediate-mode. Trait ini adalah
//! jalur ekstensi: tipe apa pun yang mengimplementasikannya dapat
//! ditampilkan dengan `gui.add(widget)`, termasuk widget buatan pengguna
//! yang dibangun dari widget bawaan.

use crate::context::FoxGui;
use crate::response::Response;

/// Sebuah widget yang dapat ditampilkan satu kali pada frame aktif.
///
/// Implementasi mengonsumsi `self` (widget immediate-mode dibuat ulang
/// setiap frame, jadi tidak ada alasan menyimpannya).
pub trait Widget {
    /// Menata, menginteraksikan, dan menggambar widget ini,
    /// lalu mengembalikan respons interaksinya.
    fn ui(self, gui: &mut FoxGui) -> Response;
}

impl FoxGui {
    /// Menampilkan widget kustom yang mengimplementasikan [`Widget`].
    pub fn add<W: Widget>(&mut self, widget: W) -> Response {
        widget.ui(self)
    }
}
