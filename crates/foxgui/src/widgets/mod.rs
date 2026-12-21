//! FoxGui's built-in widgets.
//!
//! Each widget is a method on [`crate::FoxGui`] that, in a single
//! call: computes its size, allocates an area from the active layout,
//! processes input, records draw commands, and returns a
//! [`crate::Response`]. Widget values remain owned by the application.

pub mod button;
pub mod checkbox;
pub mod label;
pub mod separator;
pub mod slider;
pub mod text_edit;
pub mod window;

pub use button::Button;
pub use label::Label;
pub use window::{WindowBuilder, MIN_WINDOW_SIZE};
