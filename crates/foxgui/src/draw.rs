//! Draw commands: the core's output, processed by the renderer backend.
//!
//! The core draws nothing itself. Each frame produces a
//! [`DrawData`] containing an ordered list of [`DrawCommand`]s (painter's order:
//! later commands are drawn on top of earlier ones). A backend is
//! free to translate them to wgpu, OpenGL, a software rasterizer, or
//! even just print them, like the headless example in `examples/`.
//!
//! ## Clipping contract for backends
//!
//! Clipping is a *stack* whose semantics the core has already computed:
//!
//! - The initial clip (before the first `PushClip`) is the whole drawing area:
//!   the rect from `(0, 0)` to [`DrawData::window_size`]. The backend must
//!   confine all drawing to that area.
//! - [`DrawCommand::PushClip`] carries the **effective** clip rect: the core has
//!   already intersected it with all active parent clips. The backend
//!   simply *replaces* the active clip with that rect (e.g. a scissor rect),
//!   **without** intersecting again. A zero-sized rect means nothing is
//!   visible until the next `PopClip`.
//! - [`DrawCommand::PopClip`] restores the previous effective clip.
//! - The core guarantees that `PushClip`/`PopClip` pairs in [`DrawData`]
//!   are always balanced and never close the initial clip.
//!
//! Because the published rect is the same effective clip used by the
//! core's hit-testing, the visible area and the clickable area always
//! agree.
//!
//! ## Coordinate, DPI, and color contract
//!
//! All coordinates and sizes in this module are in **logical pixels**:
//! origin `(0, 0)` at the top-left of the drawing area, X to the right, Y down.
//! The core never multiplies coordinates by the DPI factor; the renderer
//! multiplies all geometry (including `font_size`, line and border
//! thickness, rounding, and clip rects) by
//! [`DrawData::pixels_per_point`] exactly once, or installs an
//! equivalent scale transform. Coordinates may lie outside the drawing
//! area (e.g. a window dragged out); the backend clips them to the
//! framebuffer via the initial clip.
//!
//! Colors are sRGB with straight alpha; see [`Color`] and the full
//! contract document `docs/backend-contract.md` in the repository.

use crate::geometry::{Rect, Vec2};
use crate::style::Color;

/// The mouse cursor shape the core requests for this frame.
///
/// The core only *requests*; the platform backend applies it to the
/// system cursor (e.g. winit's `CursorIcon`). The request is conveyed
/// via [`DrawData::mouse_cursor`] and applies until the next frame
/// replaces it. A backend that does not support a particular shape
/// may fall back to the default cursor.
///
/// `#[non_exhaustive]`: new shapes may be added without a breaking
/// change; backends must provide a wildcard `_` arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum MouseCursor {
    /// The default arrow cursor.
    #[default]
    Default,
    /// Text cursor (I-beam) over a text input field.
    Text,
    /// Horizontal double-headed arrow (right/left edge resize).
    ResizeHorizontal,
    /// Vertical double-headed arrow (bottom/top edge resize).
    ResizeVertical,
    /// Diagonal double-headed arrow (bottom-right corner resize).
    ResizeDiagonal,
}

/// A single primitive drawing command.
///
/// `#[non_exhaustive]`: new variants (e.g. images/textures) may be
/// added without a breaking change. A backend that `match`es this enum
/// **must** provide a wildcard `_` arm and ignore commands it does
/// not recognize, rather than panic.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DrawCommand {
    /// A filled rect, with corners rounded by `rounding`
    /// (`0.0` = square corners). The border is drawn if `border_width > 0.0`.
    ///
    /// Semantics the backend must honor:
    ///
    /// - The fill and border lie entirely **inside** `rect`;
    ///   the border does not expand the rect (layout and hit-testing use
    ///   `rect` as-is). The border is a ring along the rect's inner edge,
    ///   `border_width` thick, following the corner rounding.
    /// - `rounding` is the corner radius, clamped by the backend to
    ///   `0.0..=min(width, height) / 2`. A negative/NaN value means `0.0`.
    /// - `border_width` is clamped by the backend to `min(width, height) / 2`;
    ///   a non-positive/NaN value means no border.
    /// - A zero- or negative-sized rect draws nothing.
    Rect {
        /// The rect area.
        rect: Rect,
        /// Fill color.
        color: Color,
        /// Corner rounding radius.
        rounding: f32,
        /// Border thickness; `0.0` = no border.
        border_width: f32,
        /// Border color (ignored if `border_width == 0.0`).
        border_color: Color,
    },
    /// A filled circle (e.g. a slider grab).
    /// A negative/NaN radius means nothing is drawn.
    Circle {
        /// Center point.
        center: Vec2,
        /// Radius.
        radius: f32,
        /// Fill color.
        color: Color,
    },
    /// A straight line from `from` to `to`.
    ///
    /// `width` is the thickness perpendicular to the line direction, centered on
    /// the `from`–`to` segment. The ends are flat (*butt cap*): the line does not
    /// extend past its endpoints, and separate segments are not joined
    /// by the backend. A non-positive/NaN `width`
    /// means nothing is drawn.
    Line {
        /// Start point.
        from: Vec2,
        /// End point.
        to: Vec2,
        /// Line color.
        color: Color,
        /// Line thickness.
        width: f32,
    },
    /// A single line of text at the top-left position `pos`.
    ///
    /// `pos` is the top-left corner of the text **line box**: `pos.x`
    /// is the starting advance (pen) position of the first character, and `pos.y`
    /// is the top edge of the line box whose height equals the core's text
    /// measurement result (see [`crate::TextMeasurer`]). The backend
    /// places the baseline inside that box according to its font's ascent,
    /// so the drawn text occupies the same box
    /// that layout allocated.
    ///
    /// `font_size` is the em size in logical pixels. The backend is
    /// responsible for the actual font (family/weight are the backend's
    /// choice; the core does not yet specify font identity), shaping,
    /// and missing glyphs — text must not make the backend panic,
    /// including control characters/newlines (the core does not wrap lines).
    Text {
        /// Top-left corner of the text line box.
        pos: Vec2,
        /// The string to draw.
        text: String,
        /// Text color.
        color: Color,
        /// Requested font em size in logical pixels.
        font_size: f32,
    },
    /// Start confining subsequent drawing to `rect`.
    ///
    /// `rect` is the **effective** clip, already intersected by the core
    /// with all its parent clips; the backend replaces the active clip
    /// with it as-is (no additional intersection) and restores the
    /// previous clip on [`DrawCommand::PopClip`]. See the clipping
    /// contract in the module documentation.
    PushClip {
        /// The effective clip area.
        rect: Rect,
    },
    /// End the most recent clipping opened by [`DrawCommand::PushClip`],
    /// restoring the previous effective clip.
    PopClip,
}

/// The draw command list for one frame, in drawing order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrawList {
    commands: Vec<DrawCommand>,
}

impl DrawList {
    /// An empty draw list.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty draw list with room for `capacity` commands
    /// before it has to grow.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            commands: Vec::with_capacity(capacity),
        }
    }

    /// How many commands the list can hold before growing.
    pub fn capacity(&self) -> usize {
        self.commands.capacity()
    }

    /// Append one command to the end of the list.
    pub fn push(&mut self, command: DrawCommand) {
        self.commands.push(command);
    }

    /// All commands, in drawing order.
    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    /// Number of commands.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Clear the list (reused across frames).
    pub fn clear(&mut self) {
        self.commands.clear();
    }

    /// A summary of command counts per kind, useful for the headless
    /// example and for debugging backends.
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

/// Per-kind command counts from [`DrawList::summary`].
///
/// `#[non_exhaustive]`: new count fields may be added alongside new
/// [`DrawCommand`] variants. Read the fields you need; do not
/// construct this struct with a literal outside this crate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DrawSummary {
    /// Number of rects.
    pub rects: usize,
    /// Number of circles.
    pub circles: usize,
    /// Number of lines.
    pub lines: usize,
    /// Number of texts.
    pub texts: usize,
    /// Number of `PushClip`s.
    pub push_clips: usize,
    /// Number of `PopClip`s.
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

/// The final result of one frame from [`crate::FoxGui::end_frame`],
/// ready to hand to the renderer backend.
///
/// `#[non_exhaustive]`: new fields may be added without a breaking
/// change. `DrawData` is only produced by the core; backends read it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DrawData {
    /// This frame's drawing commands, in drawing order
    /// (painter's order: later on top). The backend must not
    /// reorder commands in a way that changes the result,
    /// including across clip changes.
    pub draw_list: DrawList,
    /// This frame's drawing area size in logical pixels
    /// (from [`crate::Input::window_size`]).
    pub window_size: Vec2,
    /// This frame's DPI scale factor (from
    /// [`crate::Input::pixels_per_point`], already sanitized by the core):
    /// physical pixels per logical pixel. The renderer multiplies all
    /// logical geometry by this value exactly once to
    /// obtain framebuffer physical pixels.
    pub pixels_per_point: f32,
    /// The mouse cursor shape the core requests this frame (e.g. a resize
    /// arrow at a window edge, an I-beam over text input). The platform
    /// backend applies it after `end_frame`; see
    /// [`MouseCursor`].
    pub mouse_cursor: MouseCursor,
}

impl DrawData {
    /// All drawing commands, in drawing order.
    pub fn commands(&self) -> &[DrawCommand] {
        self.draw_list.commands()
    }

    /// Number of drawing commands.
    pub fn len(&self) -> usize {
        self.draw_list.len()
    }

    /// Whether there is nothing to draw.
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
            text: "hello".to_string(),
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
