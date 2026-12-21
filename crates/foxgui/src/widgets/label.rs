//! The static text widget.

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::id::split_label;
use crate::response::Response;
use crate::widget::Widget;

/// Static text as a [`Widget`] value, for use with `gui.add(...)`.
#[derive(Debug, Clone, Copy)]
#[must_use = "Label tidak menggambar apa pun sampai diserahkan ke gui.add(...)"]
pub struct Label<'a> {
    text: &'a str,
}

impl<'a> Label<'a> {
    /// Create a new label.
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
    /// Show static text.
    ///
    /// Supports the `##` separator: `gui.label("Halo##sapaan")` displays
    /// `Halo` with identity `sapaan`.
    pub fn label(&mut self, text: &str) -> Response {
        let (display, _) = split_label(text);
        let size = self.measure_text(display);
        let rect = self.allocate(size);
        let id = self.make_id(text);

        let mut response = Response::new(id, rect);
        // Hover respects the effective clip and window occlusion, just like
        // interactive widgets, so a covered label does not claim to be hovered.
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
