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
//!
//! ## Keterbatasan prototipe (Tahap 2)
//!
//! - Teks digambar glyphon dengan font sistem, tetapi pengukuran
//!   layout core masih aproksimasi bawaan (`ApproxTextMeasurer`)
//!   sampai Tahap 3 memasang metrik asli lewat `TextMeasurer`.
//!   Akibatnya teks dapat sedikit lebih lebar/sempit dari kotak
//!   widget yang dialokasikan layout.
//! - Redraw berkelanjutan dibatasi vsync; belum ada invalidasi
//!   on-demand.
//! - Satu window, tanpa MSAA.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod app;
pub mod platform;
pub mod renderer;
pub mod tessellate;

pub use app::{run, AppConfig};
pub use platform::InputAccumulator;
pub use renderer::WgpuRenderer;
