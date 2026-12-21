//! Widget tombol.

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::Vec2;
use crate::id::split_label;
use crate::response::Response;
use crate::widget::Widget;

/// Tombol sebagai nilai [`Widget`], untuk dipakai dengan `gui.add(...)`.
#[derive(Debug, Clone, Copy)]
#[must_use = "Button tidak menggambar apa pun sampai diserahkan ke gui.add(...)"]
pub struct Button<'a> {
    label: &'a str,
}

impl<'a> Button<'a> {
    /// Membuat tombol baru.
    pub fn new(label: &'a str) -> Self {
        Self { label }
    }
}

impl Widget for Button<'_> {
    fn ui(self, gui: &mut FoxGui) -> Response {
        gui.button(self.label)
    }
}

impl FoxGui {
    /// Menampilkan tombol. Periksa [`Response::clicked`] untuk reaksi klik.
    ///
    /// Klik terdaftar saat tombol ditekan *dan* dilepas di atas tombol
    /// yang sama, sehingga pengguna dapat membatalkan dengan menyeret
    /// mouse keluar sebelum melepas.
    pub fn button(&mut self, label: &str) -> Response {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let padding = self.style().frame_padding;
        let size = Vec2::new(text_size.x + padding.x * 2.0, self.style().frame_height());
        let rect = self.allocate(size);
        let id = self.make_id(label);
        let response = self.interact(id, rect);

        let colors = self.style().colors;
        let bg = if self.is_active(id) && response.hovered() {
            colors.button_active
        } else if response.hovered() {
            colors.button_hovered
        } else {
            colors.button
        };

        self.draw(DrawCommand::Rect {
            rect,
            color: bg,
            rounding: self.style().rounding,
            border_width: self.style().border_width,
            border_color: colors.border,
        });
        self.draw(DrawCommand::Text {
            pos: Vec2::new(
                rect.min.x + (rect.width() - text_size.x) * 0.5,
                rect.min.y + (rect.height() - text_size.y) * 0.5,
            ),
            text: display.to_string(),
            color: colors.text,
            font_size: self.style().font_size,
        });
        response
    }
}
