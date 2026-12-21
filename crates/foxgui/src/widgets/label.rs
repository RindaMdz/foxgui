//! Widget teks statis.

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::id::split_label;
use crate::response::Response;
use crate::widget::Widget;

/// Teks statis sebagai nilai [`Widget`], untuk dipakai dengan `gui.add(...)`.
#[derive(Debug, Clone, Copy)]
#[must_use = "Label tidak menggambar apa pun sampai diserahkan ke gui.add(...)"]
pub struct Label<'a> {
    text: &'a str,
}

impl<'a> Label<'a> {
    /// Membuat label baru.
    pub fn new(text: &'a str) -> Self {
        Self { text }
    }
}

impl Widget for Label<'_> {
    fn ui(self, gui: &mut FoxGui) -> Response {
        gui.label(self.text)
    }
}

impl FoxGui {
    /// Menampilkan teks statis.
    ///
    /// Mendukung pemisah `##`: `gui.label("Halo##sapaan")` menampilkan
    /// `Halo` dengan identitas `sapaan`.
    pub fn label(&mut self, text: &str) -> Response {
        let (display, _) = split_label(text);
        let size = self.measure_text(display);
        let rect = self.allocate(size);
        let id = self.make_id(text);

        let mut response = Response::new(id, rect);
        // Hover menghormati clip efektif dan oklusi window, sama seperti
        // widget interaktif, agar label yang tertutup tidak mengaku hover.
        let hovered = rect.contains(self.input().mouse_pos)
            && self.current_clip().contains(self.input().mouse_pos)
            && self.mouse_reaches_current();
        response.set_hovered(hovered);

        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: rect.min,
                text: display.to_string(),
                color: self.style().colors.text,
                font_size: self.style().font_size,
            });
        }
        response
    }
}
