//! # FoxGui Backend wgpu + winit
//!
//! Backend resmi pertama FoxGui: membuka window dengan winit,
//! menerjemahkan event-nya menjadi [`foxgui::Input`], dan
//! menggambar [`foxgui::DrawData`] dengan wgpu — mengikuti kontrak
//! persis di `docs/backend-contract.md` pada repository.
//!
//! ## Cara termudah
//!
//! ```no_run
//! use foxgui_backend_wgpu::{run, AppConfig};
//!
//! let mut clicks = 0u32;
//! run(AppConfig::default(), move |gui| {
//!     if gui.window("Demo").begin() {
//!         gui.label("Halo dari FoxGui!");
//!         if gui.button("Klik saya").clicked() {
//!             clicks += 1;
//!         }
//!         gui.label(&format!("Klik: {clicks}"));
//!         gui.window_end();
//!     }
//! });
//! ```
//!
//! ## Bagian-bagiannya
//!
//! - [`app`] — runner window + event loop + frame loop.
//! - [`platform`] — akumulasi event winit menjadi `Input` core
//!   (koordinat fisik dibagi skala DPI menjadi piksel logis).
//! - [`renderer`] — renderer wgpu untuk `DrawData` (bentuk +
//!   teks glyphon), painter's order dan clip persis kontrak.
//! - [`tessellate`] — geometri murni tanpa GPU: `DrawData` menjadi
//!   segmen segitiga/teks; dapat diuji unit tanpa display.
//! - [`text`] — pengukuran teks asli (Tahap 3):
//!   [`CosmicTextMeasurer`] berbagi satu `FontSystem` cosmic-text
//!   dengan renderer glyphon, jadi lebar yang diukur layout core
//!   sama dengan lebar yang digambar. Runner memasangnya otomatis;
//!   keluarga font dapat dipilih lewat
//!   [`AppConfig::font_family`].
//!
//! ## Keterbatasan prototipe
//!
//! - Teks memakai font sistem lewat glyphon/cosmic-text (atlas
//!   internal glyphon); tidak ada font yang dibundel. Bila mesin
//!   tidak punya font sistem, pengukuran jatuh ke aproksimasi core
//!   dan teks mungkin tidak tergambar.
//! - Redraw berkelanjutan dibatasi vsync; belum ada invalidasi
//!   on-demand.
//! - Satu window, tanpa MSAA.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod app;
pub mod platform;
pub mod renderer;
pub mod tessellate;
pub mod text;

pub use app::{run, AppConfig};
pub use platform::InputAccumulator;
pub use renderer::WgpuRenderer;
pub use text::{CosmicTextMeasurer, FontConfig, SharedFontSystem, LINE_HEIGHT_SCALE};
