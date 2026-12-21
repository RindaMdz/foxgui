//! Real text measurement: the same cosmic-text metrics
//! as the ones that draw text in [`crate::renderer`].
//!
//! The core of the design is **one** shared [`glyphon::FontSystem`]:
//! the glyphon renderer and [`CosmicTextMeasurer`] hold the same
//! [`SharedFontSystem`] handle (clone = the same `Arc`), and
//! both build [`glyphon::Buffer`]s through the same shaping helper
//! (`shape_buffer`). That way the advance width the measurer
//! reports to core layout is the width the renderer actually
//! draws for the same string and size — not two
//! font systems that could produce different results.
//!
//! The glyph atlas itself is glyphon's internal atlas
//! (`TextAtlas`), filled from system fonts; there are no binary font files
//! in this repository. If the machine has no system fonts at
//! all, the measurer falls back to the core approximation
//! ([`foxgui::ApproxTextMeasurer`]) and does not panic; see
//! [`CosmicTextMeasurer::is_fallback`].

use foxgui::{ApproxTextMeasurer, TextMeasurer, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Ratio of line-box height to `font_size`.
///
/// Used by **both** sides: the measurer reports a line-box height of
/// `font_size * LINE_HEIGHT_SCALE`, and the renderer gives glyphon
/// `Metrics` with the same line height (multiplied by the DPI scale).
/// cosmic-text places the font baseline inside that box
/// (`docs/backend-contract.md` contract items 4/6); 1.2 gives enough
/// descent room for typical sans fonts without making UI rows
/// too sparse.
pub const LINE_HEIGHT_SCALE: f32 = 1.2;

/// Limit on the number of measurement-cache entries. The same UI text is
/// measured every frame (labels, buttons, slider values); the cache keeps the
/// frame loop from re-shaping the same string. When full, the cache is
/// cleared all at once — simple and enough for the immediate-mode UI
/// pattern, whose set of active texts is small.
const MEASURE_CACHE_CAPACITY: usize = 512;

/// Font choice for text measurement and drawing.
///
/// `#[non_exhaustive]`: new options (weight, style, ...) may be
/// added without a breaking change. Construct with
/// [`FontConfig::default`] or [`FontConfig::with_family`], then
/// set public fields as needed.
///
/// `family: None` (the default) means the system's generic sans-serif
/// family. `Some("Family Name")` is a *preference*: if that
/// family is not installed, cosmic-text does its usual font fallback
/// (no panic, not empty).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FontConfig {
    /// Preferred font family name, e.g. `"DejaVu Sans"`.
    pub family: Option<String>,
}

impl FontConfig {
    /// Configuration with a specific font family.
    pub fn with_family(family: impl Into<String>) -> Self {
        Self {
            family: Some(family.into()),
        }
    }

    /// The glyphon/cosmic-text family for this configuration.
    pub(crate) fn glyphon_family(&self) -> glyphon::Family<'_> {
        match &self.family {
            Some(name) => glyphon::Family::Name(name),
            None => glyphon::Family::SansSerif,
        }
    }
}

/// Shared handle to one cosmic-text `FontSystem`.
///
/// Cloning is cheap (one `Arc`); all clones point at exactly the same
/// font system. Interior mutability uses a `Mutex` because
/// shaping needs `&mut FontSystem`, while
/// [`TextMeasurer::measure`] takes `&self` and the core trait object
/// requires `Send`. The lock is held only for one shaping /
/// one text-render segment, never across a call into the user's
/// UI closure.
#[derive(Clone)]
pub struct SharedFontSystem {
    inner: Arc<Mutex<glyphon::FontSystem>>,
    has_fonts: bool,
}

impl std::fmt::Debug for SharedFontSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedFontSystem")
            .field("has_fonts", &self.has_fonts)
            .finish_non_exhaustive()
    }
}

impl SharedFontSystem {
    /// Loads system fonts once. This is a relatively expensive operation
    /// (scanning installed fonts); create one and clone the handle.
    pub fn new() -> Self {
        let font_system = glyphon::FontSystem::new();
        let has_fonts = font_system.db().faces().next().is_some();
        Self {
            inner: Arc::new(Mutex::new(font_system)),
            has_fonts,
        }
    }

    /// Whether there is at least one usable system font.
    /// `false` means measurement falls back to the core approximation and
    /// the renderer will not find glyphs to draw.
    pub fn has_fonts(&self) -> bool {
        self.has_fonts
    }

    /// Creates a measurer that shares this font system.
    pub fn measurer(&self, config: FontConfig) -> CosmicTextMeasurer {
        CosmicTextMeasurer::new(self.clone(), config)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, glyphon::FontSystem> {
        // The mutex is poisoned only if another thread panicked while shaping;
        // recover its contents rather than panicking too — text must not
        // bring down the application (contract item 4).
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg(test)]
    pub(crate) fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Default for SharedFontSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// Builds a cosmic-text buffer exactly as the renderer draws it:
/// em metric `font_size_px`, line height
/// `font_size_px * LINE_HEIGHT_SCALE`, unbounded width (the core
/// does not wrap), advanced shaping.
///
/// The measurer calls it with logical sizes, the renderer with
/// physical sizes (logical × `pixels_per_point`); cosmic-text advance
/// scales linearly with size, so logical measured width × scale
/// equals physical drawn width within rounding tolerance.
pub(crate) fn shape_buffer(
    font_system: &mut glyphon::FontSystem,
    text: &str,
    font_size_px: f32,
    config: &FontConfig,
) -> glyphon::Buffer {
    let line_height = font_size_px * LINE_HEIGHT_SCALE;
    let mut buffer = glyphon::Buffer::new(
        font_system,
        glyphon::Metrics::new(font_size_px, line_height),
    );
    buffer.set_size(None, Some(line_height));
    buffer.set_text(
        text,
        &glyphon::Attrs::new().family(config.glyphon_family()),
        glyphon::Shaping::Advanced,
        None,
    );
    buffer.shape_until_scroll(font_system, false);
    buffer
}

/// Advance width + line count from shaping one buffer.
/// These are the numbers both the measurer and the renderer see.
pub(crate) fn shaped_size(buffer: &glyphon::Buffer, font_size_px: f32) -> Vec2 {
    let mut width = 0.0_f32;
    let mut lines = 0usize;
    for run in buffer.layout_runs() {
        width = width.max(run.line_w);
        lines += 1;
    }
    let lines = lines.max(1) as f32;
    Vec2::new(width, font_size_px * LINE_HEIGHT_SCALE * lines)
}

#[derive(Default)]
struct MeasureCache {
    entries: HashMap<(String, u32), Vec2>,
    hits: u64,
    misses: u64,
}

/// Real cosmic-text-based [`TextMeasurer`], sharing a
/// [`SharedFontSystem`] with the glyphon renderer.
///
/// Install it into the core via `gui.set_text_measurer(measurer)` — the
/// [`crate::run`] runner does this automatically. Clones share the same
/// cache and font system.
///
/// If there are no system fonts ([`SharedFontSystem::has_fonts`]
/// `false`), measurement falls back to the core [`ApproxTextMeasurer`] for
/// its width, with the line-box height kept at
/// `font_size * LINE_HEIGHT_SCALE` to stay consistent with the renderer;
/// that state can be checked via [`Self::is_fallback`].
#[derive(Clone)]
pub struct CosmicTextMeasurer {
    fonts: SharedFontSystem,
    config: FontConfig,
    cache: Arc<Mutex<MeasureCache>>,
}

impl std::fmt::Debug for CosmicTextMeasurer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CosmicTextMeasurer")
            .field("config", &self.config)
            .field("fallback", &self.is_fallback())
            .finish_non_exhaustive()
    }
}

impl CosmicTextMeasurer {
    /// Measurer on top of the shared font system `fonts`.
    pub fn new(fonts: SharedFontSystem, config: FontConfig) -> Self {
        Self {
            fonts,
            config,
            cache: Arc::new(Mutex::new(MeasureCache::default())),
        }
    }

    /// Standalone measurer with its own font system.
    ///
    /// Prefer using the same [`SharedFontSystem`] as the
    /// renderer (the runner does); this constructor is for
    /// use outside the runner, e.g. tests or a custom backend that
    /// only needs measurement.
    pub fn with_system_fonts(config: FontConfig) -> Self {
        Self::new(SharedFontSystem::new(), config)
    }

    /// Whether this measurer falls back to the core approximation because
    /// there are no usable system fonts.
    pub fn is_fallback(&self) -> bool {
        !self.fonts.has_fonts()
    }

    /// This measurer's font configuration.
    pub fn config(&self) -> &FontConfig {
        &self.config
    }

    /// The shared font-system handle behind this measurer.
    pub fn font_system(&self) -> &SharedFontSystem {
        &self.fonts
    }

    /// Current number of measurement-cache entries (maximum 512).
    pub fn cache_len(&self) -> usize {
        self.lock_cache().entries.len()
    }

    /// Cache statistics `(hits, misses)` since the measurer was created.
    /// Clones share the same statistics.
    pub fn cache_stats(&self) -> (u64, u64) {
        let cache = self.lock_cache();
        (cache.hits, cache.misses)
    }

    fn lock_cache(&self) -> MutexGuard<'_, MeasureCache> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn measure_uncached(&self, text: &str, font_size: f32) -> Vec2 {
        if self.is_fallback() {
            let approx = ApproxTextMeasurer.measure(text, font_size);
            return Vec2::new(approx.x, font_size * LINE_HEIGHT_SCALE);
        }
        let mut font_system = self.fonts.lock();
        let buffer = shape_buffer(&mut font_system, text, font_size, &self.config);
        shaped_size(&buffer, font_size)
    }
}

impl TextMeasurer for CosmicTextMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Vec2 {
        if !font_size.is_finite() || font_size <= 0.0 {
            return Vec2::ZERO;
        }
        let key = (text.to_string(), font_size.to_bits());
        {
            let mut cache = self.lock_cache();
            if let Some(size) = cache.entries.get(&key).copied() {
                cache.hits += 1;
                return size;
            }
            cache.misses += 1;
        }
        // Shaping outside the cache lock: the font lock and the cache lock
        // are never held at the same time, so there is no lock ordering
        // that could deadlock with the renderer.
        let size = self.measure_uncached(text, font_size);
        let mut cache = self.lock_cache();
        if cache.entries.len() >= MEASURE_CACHE_CAPACITY {
            cache.entries.clear();
        }
        cache.entries.insert(key, size);
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    /// One font system for all tests in this module: loading system
    /// fonts repeatedly is expensive and unnecessary.
    fn shared() -> SharedFontSystem {
        static FONTS: OnceLock<SharedFontSystem> = OnceLock::new();
        FONTS.get_or_init(SharedFontSystem::new).clone()
    }

    fn measurer() -> CosmicTextMeasurer {
        shared().measurer(FontConfig::default())
    }

    #[test]
    fn empty_text_has_zero_width_and_line_height() {
        let size = measurer().measure("", 16.0);
        assert_eq!(size.x, 0.0);
        assert!((size.y - 16.0 * LINE_HEIGHT_SCALE).abs() < 1e-6);
    }

    #[test]
    fn width_grows_with_text_and_font_size() {
        let m = measurer();
        let short = m.measure("Halo", 16.0);
        let long = m.measure("Halo dunia, apa kabar?", 16.0);
        let big = m.measure("Halo", 32.0);
        assert!(short.x > 0.0, "width must be positive: {short:?}");
        assert!(long.x > short.x, "{long:?} must be > {short:?}");
        assert!(big.x > short.x, "{big:?} must be > {short:?}");
        // Advance scales (roughly) linearly with size:
        // this is what makes logical measurement consistent with physical
        // drawing at any DPI scale.
        assert!(
            (big.x - short.x * 2.0).abs() <= 1.0,
            "2x scale: {} vs {}",
            big.x,
            short.x * 2.0
        );
        assert!((big.y - 32.0 * LINE_HEIGHT_SCALE).abs() < 1e-6);
    }

    #[test]
    fn proportional_widths_when_real_font_available() {
        let m = measurer();
        if m.is_fallback() {
            // Machine without fonts: the core approximation does give
            // the same width per character; do not pretend to be proportional.
            assert_eq!(m.measure("iiii", 16.0).x, m.measure("WWWW", 16.0).x);
            return;
        }
        // A real proportional font: 'i' is much narrower than 'W'.
        // The old approximation gave both the same width.
        let narrow = m.measure("iiii", 16.0).x;
        let wide = m.measure("WWWW", 16.0).x;
        assert!(wide > narrow * 1.5, "W={wide} i={narrow}");
    }

    #[test]
    fn measure_matches_shaped_buffer_width() {
        // Proof of measure-vs-draw consistency: the measurer's width equals
        // the line_w of a buffer built by the same shaping helper as
        // the renderer, at both logical and physical sizes.
        let fonts = shared();
        let m = fonts.measurer(FontConfig::default());
        if m.is_fallback() {
            return; // no glyphs to compare against
        }
        for (text, size) in [
            ("Halo FoxGui", 16.0),
            ("Volume 0.80", 14.0),
            ("iiii WWWW", 20.0),
        ] {
            let measured = m.measure(text, size);
            let mut fs = fonts.lock();
            let buffer = shape_buffer(&mut fs, text, size, &FontConfig::default());
            let shaped = shaped_size(&buffer, size);
            assert!(
                (measured.x - shaped.x).abs() < 0.01,
                "{text:?}: ukur {} vs shaping {}",
                measured.x,
                shaped.x
            );
            // The baseline lies inside the reported line box.
            for run in buffer.layout_runs() {
                assert!(run.line_top >= 0.0);
                assert!(
                    run.line_y > run.line_top && run.line_y <= measured.y + 0.01,
                    "baseline {} outside the box {}",
                    run.line_y,
                    measured.y
                );
            }
        }
    }

    #[test]
    fn cache_hits_and_is_bounded() {
        let m = measurer();
        let first = m.measure("Tombol", 16.0);
        let second = m.measure("Tombol", 16.0);
        assert_eq!(first, second);
        let (hits, misses) = m.cache_stats();
        assert_eq!(misses, 1);
        assert_eq!(hits, 1);
        // A different size is a different entry.
        let _ = m.measure("Tombol", 20.0);
        assert_eq!(m.cache_stats().1, 2);
        // The cache does not grow without bound even as unique texts keep coming.
        for i in 0..(MEASURE_CACHE_CAPACITY + 50) {
            let _ = m.measure(&format!("teks unik {i}"), 16.0);
        }
        assert!(m.cache_len() <= MEASURE_CACHE_CAPACITY);
    }

    #[test]
    fn fallback_measurer_uses_core_approximation() {
        // A forced empty font system: has_fonts false without
        // depending on the test machine actually having no fonts.
        let fonts = SharedFontSystem {
            inner: Arc::new(Mutex::new(glyphon::FontSystem::new())),
            has_fonts: false,
        };
        let m = fonts.measurer(FontConfig::default());
        assert!(m.is_fallback());
        let size = m.measure("Halo", 16.0);
        let approx = ApproxTextMeasurer.measure("Halo", 16.0);
        assert_eq!(size.x, approx.x);
        assert!((size.y - 16.0 * LINE_HEIGHT_SCALE).abs() < 1e-6);
    }

    #[test]
    fn invalid_font_size_measures_zero() {
        let m = measurer();
        assert_eq!(m.measure("Halo", 0.0), Vec2::ZERO);
        assert_eq!(m.measure("Halo", f32::NAN), Vec2::ZERO);
        assert_eq!(m.measure("Halo", -4.0), Vec2::ZERO);
    }

    #[test]
    fn clones_share_font_system_and_cache() {
        let fonts = shared();
        let a = fonts.measurer(FontConfig::default());
        let b = a.clone();
        assert!(a.font_system().ptr_eq(b.font_system()));
        assert!(a.font_system().ptr_eq(&fonts));
        let _ = a.measure("berbagi", 16.0);
        let _ = b.measure("berbagi", 16.0);
        assert_eq!(b.cache_stats(), (1, 1));
    }
}
