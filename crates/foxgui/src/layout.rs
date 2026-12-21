//! A simple cursor-based layout engine.
//!
//! Layout is a stack of *layout frames*. Each frame has a
//! cursor: the point where the next widget is placed. A vertical frame
//! moves the cursor down after each widget; a horizontal frame
//! moves it right and remembers the tallest row height, then when
//! closed moves the parent cursor down by that row height.
//!
//! This is deliberately far simpler than a full layout engine
//! (flexbox/grid). For the MVP, cursor + spacing is enough and easy to
//! predict; richer layout can be added on top of this foundation.

use crate::geometry::{Rect, Vec2};

/// The direction widgets are arranged in within a layout frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Vertical,
    Horizontal,
}

/// One layout level (screen root, window content, or a horizontal row).
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayoutFrame {
    pub direction: Direction,
    /// The point where the next widget is placed.
    pub cursor: Vec2,
    /// The row/column starting X, to return to when a horizontal row ends.
    pub start_x: f32,
    /// The frame's starting Y, for computing content height when it closes.
    pub start_y: f32,
    /// Width available for this frame's content.
    pub available_width: f32,
    /// Height of the tallest widget in the current horizontal row.
    pub row_height: f32,
    /// Width of the widest widget this frame has allocated. Used by a
    /// vertical column inside a horizontal row so the width it
    /// consumes is its content width, not the entire available width
    /// (finding S5 of the architecture review).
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

    /// Allocate an area of `size` for the next widget,
    /// move the cursor according to direction and `spacing`, and return
    /// the allocated rect.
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

    /// Remaining width from the cursor to the frame's right edge.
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
