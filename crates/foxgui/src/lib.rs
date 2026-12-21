//! # FoxGui
//!
//! Library GUI *immediate-mode* yang bersih dan modular untuk Rust,
//! terinspirasi oleh konsep immediate-mode GUI secara umum.
//!
//! ## Ide dasar
//!
//! Tidak ada pohon widget yang disimpan. Setiap frame, aplikasi
//! *mendeskripsikan ulang* UI-nya dengan memanggil widget, dan langsung
//! bereaksi terhadap [`Response`] yang dikembalikan:
//!
//! ```rust
//! use foxgui::{FoxGui, Input};
//!
//! let mut gui = FoxGui::new();
//! let mut enabled = true;
//!
//! // `input` biasanya datang dari backend platform (winit, SDL, ...).
//! // Di sini kita memakai input kosong agar contoh dapat berjalan headless.
//! let input = Input::default();
//! gui.begin_frame(input);
//!
//! if gui.window("Demo Window").begin() {
//!     gui.label("Hello from FoxGui!");
//!
//!     if gui.button("Click Me").clicked() {
//!         println!("Button clicked");
//!     }
//!
//!     gui.checkbox("Enabled", &mut enabled);
//!
//!     gui.window_end();
//! }
//!
//! // Draw list diserahkan ke backend renderer pilihan Anda.
//! let draw_data = gui.end_frame();
//! assert!(!draw_data.is_empty());
//! ```
//!
//! ## Pemisahan core dan backend
//!
//! Core FoxGui **tidak memiliki dependensi eksternal** dan tidak tahu
//! apa-apa tentang wgpu, winit, atau sistem operasi:
//!
//! - Backend platform menerjemahkan event menjadi [`Input`].
//! - Core menghasilkan [`DrawData`] berisi [`DrawCommand`].
//! - Backend renderer menggambar perintah-perintah itu.
//!
//! Lihat `docs/architecture.md` di repository untuk penjelasan lengkap,
//! `docs/backend-contract.md` untuk kontrak persis yang harus dipenuhi
//! backend renderer/platform (koordinat, DPI, warna, semantik draw
//! command, pengukuran teks), dan folder `examples/` untuk contoh
//! headless yang dapat dijalankan.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod context;
pub mod draw;
pub mod geometry;
pub mod id;
pub mod input;
pub(crate) mod layout;
pub mod response;
pub(crate) mod state;
pub mod style;
pub mod text;
pub mod widget;
pub mod widgets;

pub use context::FoxGui;
pub use draw::{DrawCommand, DrawData, DrawList, DrawSummary, MouseCursor};
pub use geometry::{Rect, Vec2};
pub use id::Id;
pub use input::{Input, Key, MouseButton};
pub use response::Response;
pub use style::{Color, Colors, Style};
pub use text::{ApproxTextMeasurer, TextMeasurer};
pub use widget::Widget;
pub use widgets::{Button, Label, WindowBuilder, MIN_WINDOW_SIZE};
