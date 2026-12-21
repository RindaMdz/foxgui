//! Widget garis pemisah.

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::Vec2;
use crate::layout::Direction;
use crate::response::Response;

impl FoxGui {
    /// Menampilkan garis pemisah selebar area yang tersedia.
    /// Di dalam layout horizontal, garisnya vertikal.
    pub fn separator(&mut self) -> Response {
        let direction = self.current_direction();
        let size = match direction {
            Direction::Vertical => Vec2::new(self.available_width().max(1.0), 1.0),
            Direction::Horizontal => Vec2::new(1.0, self.style().frame_height()),
        };
        let rect = self.allocate(size);
        let id = self.make_id("##separator");

        let (from, to) = match direction {
            Direction::Vertical => (
                Vec2::new(rect.min.x, rect.min.y + 0.5),
                Vec2::new(rect.min.x + rect.width(), rect.min.y + 0.5),
            ),
            Direction::Horizontal => (
                Vec2::new(rect.min.x + 0.5, rect.min.y),
                Vec2::new(rect.min.x + 0.5, rect.min.y + rect.height()),
            ),
        };
        self.draw(DrawCommand::Line {
            from,
            to,
            color: self.style().colors.separator,
            width: 1.0,
        });
        Response::new(id, rect)
    }
}
