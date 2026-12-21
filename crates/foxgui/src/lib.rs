//! # FoxGui
//!
//! A clean, modular *immediate-mode* GUI library for Rust,
//! inspired by the general immediate-mode GUI concept.
//!
//! ## The basic idea
//!
//! There is no stored widget tree. Every frame, the application
//! *redescribes* its UI by calling widgets and reacts immediately
//! to the [`Response`] each call returns. The recommended window
//! style is the closure form, which cannot forget to close:
//!
//! ```rust
//! use foxgui::{FoxGui, Input};
//!
//! let mut gui = FoxGui::new();
//! let mut enabled = true;
//!
//! // `input` normally comes from a platform backend (winit, SDL,
//! // ...). Here we use empty input so the example runs headless.
//! let input = Input::default();
//! gui.begin_frame(input);
//!
//! gui.window("Demo Window").show(|gui| {
//!     gui.label("Hello from FoxGui!");
//!
//!     if gui.button("Click Me").clicked() {
//!         println!("Button clicked");
//!     }
//!
//!     gui.checkbox("Enabled", &mut enabled);
//! });
//!
//! // The draw list goes to your renderer backend.
//! let draw_data = gui.end_frame();
//! assert!(!draw_data.is_empty());
//! ```
//!
//! The `begin()`/`window_end()` pair is fully supported as an
//! alternative style for control flow that does not fit a closure:
//!
//! ```rust
//! use foxgui::{FoxGui, Input};
//!
//! let mut gui = FoxGui::new();
//! let mut enabled = true;
//! gui.begin_frame(Input::default());
//!
//! if gui.window("Demo Window").begin() {
//!     gui.label("Hello from FoxGui!");
//!     gui.checkbox("Enabled", &mut enabled);
//!     gui.window_end();
//! }
//!
//! let draw_data = gui.end_frame();
//! assert!(!draw_data.is_empty());
//! ```
//!
//! ## Core/backend separation
//!
//! The FoxGui core has **no external dependencies** and knows
//! nothing about wgpu, winit, or the operating system:
//!
//! - A platform backend translates events into [`Input`].
//! - The core produces [`DrawData`] containing [`DrawCommand`]s.
//! - A renderer backend draws those commands.
//!
//! See `docs/architecture.md` in the repository for the full
//! explanation, `docs/backend-contract.md` for the exact contract a
//! renderer/platform backend must satisfy (coordinates, DPI,
//! colors, draw-command semantics, text measurement), and the
//! `examples/` folder for runnable headless examples.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

// Implementation modules are crate-private: the public API is the
// re-exports below (plus `prelude`), so there is exactly one path
// to every public type and internals can be reorganized freely.
pub(crate) mod context;
pub(crate) mod draw;
pub(crate) mod geometry;
pub(crate) mod grapheme;
pub(crate) mod id;
pub(crate) mod input;
pub(crate) mod layout;
pub(crate) mod response;
pub(crate) mod state;
pub(crate) mod style;
pub(crate) mod text;
pub(crate) mod widget;
pub(crate) mod widgets;

/// The types most applications need, in one import:
/// `use foxgui::prelude::*;`
///
/// This is a curated convenience set (context, input, response,
/// geometry, style, and the widget builder types). Backend authors
/// additionally want the draw types, which stay at the crate root
/// ([`DrawData`], [`DrawCommand`], [`TextMeasurer`], ...).
pub mod prelude {
    pub use crate::{
        Button, Color, Colors, FoxGui, Input, Key, Label, Modifiers, MouseButton, Rect, Response,
        Style, Vec2, WindowBuilder,
    };
}

pub use context::FoxGui;
pub use draw::{DrawCommand, DrawData, DrawList, DrawSummary, MouseCursor};
pub use geometry::{Rect, Vec2};
pub use id::{split_label, Id};
pub use input::{Input, Key, Modifiers, MouseButton};
pub use response::Response;
pub use style::{Color, Colors, Style};
pub use text::{ApproxTextMeasurer, TextMeasurer};
pub use widget::Widget;
pub use widgets::{Button, Label, WindowBuilder, MIN_WINDOW_SIZE};
