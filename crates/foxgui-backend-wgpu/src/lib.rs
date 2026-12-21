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
//!     gui.window("Demo").show(|gui| {
//!         gui.label("Hello from FoxGui!");
//!         if gui.button("Click me").clicked() {
//!             clicks += 1;
//!         }
//!         gui.label(&format!("Clicks: {clicks}"));
//!     });
//! });
//! ```
//!
//! ## The parts
//!
//! - [`run`]/[`try_run`] with [`AppConfig`] — window runner +
//!   event loop + frame loop.
//! - [`InputAccumulator`] — accumulates winit events into the core
//!   `Input` (physical coordinates divided by the DPI scale into
//!   logical pixels), for embedding in your own event loop.
//! - [`WgpuRenderer`] — wgpu renderer for `DrawData` (shapes +
//!   glyphon text), painter's order and clipping exactly per the
//!   contract, for embedding in your own render loop.
//! - [`CosmicTextMeasurer`] — real text measurement sharing one
//!   cosmic-text `FontSystem` with the glyphon renderer, so the
//!   width the core layout measures is the width that gets drawn.
//!   The runner installs it automatically; the font family can be
//!   chosen via [`AppConfig::font_family`].
//!
//! ## Public dependencies: `wgpu` and `winit`
//!
//! Types from `wgpu` and `winit` appear in this crate's public API
//! (for example [`WgpuRenderer::new`] takes a `wgpu::Device`, and
//! [`InputAccumulator::handle_event`] takes a `winit` event), so
//! both crates are **re-exported** as [`wgpu`] and [`winit`]. Use
//! those re-exports — `foxgui_backend_wgpu::wgpu::Device` — instead
//! of adding your own `wgpu`/`winit` dependency and guessing which
//! version matches: the re-export is by construction the exact
//! version this backend was built against. If you do declare your
//! own dependency, it must resolve to the same major version, or
//! the types will not match. A `wgpu`/`winit` major-version bump
//! in this backend is a breaking change and ships in a minor
//! release before 1.0 (see the versioning policy in the README).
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

// Implementation modules are crate-private: the public API is the
// re-exports below, so there is exactly one path to every public
// type and internals (including tessellation) can change freely.
pub(crate) mod app;
pub(crate) mod platform;
pub(crate) mod renderer;
pub(crate) mod tessellate;
pub(crate) mod text;

/// The exact `wgpu` version this backend is built against,
/// re-exported because `wgpu` types appear in the public API.
/// Prefer this over declaring your own `wgpu` dependency.
pub use wgpu;
/// The exact `winit` version this backend is built against,
/// re-exported because `winit` types appear in the public API.
/// Prefer this over declaring your own `winit` dependency.
pub use winit;

pub use app::{run, try_run, AppConfig, BackendError};
pub use platform::{map_key, physical_to_logical, scroll_to_core, InputAccumulator};
pub use renderer::WgpuRenderer;
pub use text::{CosmicTextMeasurer, FontConfig, SharedFontSystem, LINE_HEIGHT_SCALE};
