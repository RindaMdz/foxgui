//! The [`Widget`] trait for reusable / custom widgets.
//!
//! Built-in widgets are available as direct methods on
//! [`crate::FoxGui`] (`gui.button(...)`, `gui.label(...)`, etc.) because
//! that form is the most ergonomic for immediate mode. This trait is the
//! extension path: any type implementing it can be
//! shown with `gui.add(widget)`, including user-made widgets
//! built from the built-in widgets.
//!
//! A deliberate limitation (finding S2 of the architecture review): custom
//! widgets can currently only **compose** built-in widgets and public
//! layout. Low-level primitives (allocating your own rect, your own draw
//! commands, shared click logic) are still crate-internal; opening that
//! access is a separate design decision (D6) not yet made,
//! so the public API surface is not locked in too early.

use crate::context::FoxGui;
use crate::response::Response;

/// A widget that can be shown once on the active frame.
///
/// Implementations consume `self` (immediate-mode widgets are recreated
/// every frame, so there is no reason to store them).
pub trait Widget {
    /// Lay out, interact with, and draw this widget,
    /// then return its interaction response.
    fn ui(self, gui: &mut FoxGui) -> Response;
}

impl FoxGui {
    /// Show a custom widget implementing [`Widget`].
    pub fn add<W: Widget>(&mut self, widget: W) -> Response {
        widget.ui(self)
    }
}
