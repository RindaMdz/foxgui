//! Widget bawaan FoxGui.
//!
//! Setiap widget adalah method pada [`crate::FoxGui`] yang, dalam satu
//! pemanggilan: menghitung ukuran, mengalokasikan area dari layout aktif,
//! memproses input, mencatat draw command, dan mengembalikan
//! [`crate::Response`]. Nilai widget tetap dimiliki aplikasi.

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
