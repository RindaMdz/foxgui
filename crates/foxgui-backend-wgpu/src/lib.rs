//! # FoxGui Backend wgpu + winit
//!
//! FoxGui's first official backend: opens a window with winit,
//! translates its events into [`foxgui::Input`], and
//! draws [`foxgui::DrawData`] with wgpu — following the contract
//! exactly as written in `docs/backend-contract.md` in the repository.
//!
//! ## The easiest way
//!
//! ```no_run
//! use foxgui_backend_wgpu::{run, AppConfig};
//!
//! let mut clicks = 0u32;
//! run(AppConfig::default(), move |gui| {
//!     if gui.window("Demo").begin() {
//!         gui.label("Hello from FoxGui!");
//!         if gui.button("Click me").clicked() {
//!             clicks += 1;
//!         }
//!         gui.label(&format!("Clicks: {clicks}"));
//!         gui.window_end();
//!     }
//! });
//! ```
//!
//! ## The parts
//!
//! - [`app`] — window runner + event loop + frame loop.
//! - [`platform`] — accumulates winit events into the core `Input`
//!   (physical coordinates divided by the DPI scale into logical pixels).
//! - [`renderer`] — wgpu renderer for `DrawData` (shapes +
//!   glyphon text), painter's order and clipping exactly per the contract.
//! - [`tessellate`] — pure geometry without a GPU: `DrawData` becomes
//!   triangle/text segments; unit-testable without a display.
//! - [`text`] — real text measurement (Stage 3):
//!   [`CosmicTextMeasurer`] shares one cosmic-text `FontSystem`
//!   with the glyphon renderer, so the width the core layout measures
//!   is the width that gets drawn. The runner installs it automatically;
//!   the font family can be chosen via
//!   [`AppConfig::font_family`].
//!
//! ## Prototype limitations
//!
//! - Text uses system fonts via glyphon/cosmic-text (glyphon's
//!   internal atlas); no font is bundled. If the machine
//!   has no system fonts, measurement falls back to the core approximation
//!   and text may not be drawn.
//! - Continuous redraw is bounded by vsync while the window is
//!   visible; there is no on-demand invalidation yet. Frames that
//!   cannot be presented (occluded/minimized, surface not ready)
//!   are skipped with backoff and do not consume input.
//! - One window, no MSAA.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod app;
pub mod platform;
pub mod renderer;
pub mod tessellate;
pub mod text;

pub use app::{run, try_run, AppConfig, BackendError};
pub use platform::InputAccumulator;
pub use renderer::WgpuRenderer;
pub use text::{CosmicTextMeasurer, FontConfig, SharedFontSystem, LINE_HEIGHT_SCALE};
