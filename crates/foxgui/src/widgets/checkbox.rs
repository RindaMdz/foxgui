//! The checkbox widget (a boolean check box).

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::{Rect, Vec2};
use crate::id::split_label;
use crate::response::Response;

impl FoxGui {
    /// Show a checkbox bound to the application's `value`.
    ///
    /// Clicking toggles the value and sets [`Response::changed`].
    /// Checkboxes do not take keyboard focus; pressing one
    /// releases any text/slider focus.
    ///
    /// # Panics
    ///
    /// Panics if another interactive widget with the same Id was
    /// already built this frame (see the [`crate::id`] module).
    pub fn checkbox(&mut self, label: &str, value: &mut bool) -> Response {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let box_size = self.style().font_size;
        let spacing = self.style().item_spacing.x;
        let size = Vec2::new(
            box_size + spacing + text_size.x,
            self.style().frame_height(),
        );
        let rect = self.allocate(size);
        let id = self.make_id(label);
        self.register_interactive_id(id, label);
        let mut response = self.interact(id, rect);

        if response.clicked() {
            *value = !*value;
            response.set_changed(true);
        }

        let colors = self.style().colors;
        let box_rect = Rect::new(
            Vec2::new(rect.min.x, rect.min.y + (rect.height() - box_size) * 0.5),
            Vec2::new(box_size, box_size),
        );
        self.draw(DrawCommand::Rect {
            rect: box_rect,
            color: if response.hovered() {
                colors.frame_hovered
            } else {
                colors.frame_bg
            },
            rounding: self.style().rounding * 0.5,
            border_width: self.style().border_width,
            border_color: colors.border,
        });

        if *value {
            // The check mark as two line segments.
            let p = box_rect.min;
            let s = box_size;
            let mid = Vec2::new(p.x + s * 0.42, p.y + s * 0.72);
            self.draw(DrawCommand::Line {
                from: Vec2::new(p.x + s * 0.18, p.y + s * 0.52),
                to: mid,
                color: colors.accent,
                width: 2.0,
            });
            self.draw(DrawCommand::Line {
                from: mid,
                to: Vec2::new(p.x + s * 0.84, p.y + s * 0.24),
                color: colors.accent,
                width: 2.0,
            });
        }

        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: Vec2::new(
                    rect.min.x + box_size + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                text: display.to_string(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
        response
    }
}
