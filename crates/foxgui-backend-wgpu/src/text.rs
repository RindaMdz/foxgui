//! Pengukuran teks asli (Tahap 3): metrik cosmic-text yang sama
//! dengan yang menggambar teks di [`crate::renderer`].
//!
//! Inti desainnya adalah **satu** [`glyphon::FontSystem`] bersama:
//! renderer glyphon dan [`CosmicTextMeasurer`] memegang handle
//! [`SharedFontSystem`] yang sama (clone = `Arc` yang sama), dan
//! keduanya membentuk [`glyphon::Buffer`] lewat helper shaping yang
//! sama (`shape_buffer`). Dengan begitu lebar advance yang
//! dilaporkan measurer ke layout core adalah lebar yang benar-benar
//! digambar renderer untuk string dan ukuran yang sama — bukan dua
//! sistem font yang bisa berbeda hasil.
//!
//! Atlas glyph-nya sendiri adalah atlas internal glyphon
//! (`TextAtlas`), diisi dari font sistem; tidak ada file font biner
//! di repository ini. Bila mesin tidak punya font sistem sama
//! sekali, measurer jatuh kembali (*fallback*) ke aproksimasi core
//! ([`foxgui::ApproxTextMeasurer`]) dan tidak panic; lihat
//! [`CosmicTextMeasurer::is_fallback`].

use foxgui::{ApproxTextMeasurer, TextMeasurer, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// Rasio tinggi kotak baris terhadap `font_size`.
///
/// Dipakai **kedua** sisi: measurer melaporkan tinggi kotak baris
/// `font_size * LINE_HEIGHT_SCALE`, dan renderer memberi glyphon
/// `Metrics` dengan line height yang sama (dikalikan skala DPI).
/// Baseline font ditempatkan cosmic-text di dalam kotak itu
/// (kontrak `docs/backend-contract.md` butir 4/6); 1.2 memberi ruang
/// descent yang cukup untuk font sans umum tanpa membuat baris UI
/// terlalu renggang.
pub const LINE_HEIGHT_SCALE: f32 = 1.2;

/// Batas jumlah entri cache pengukuran. Teks UI yang sama diukur
/// tiap frame (label, tombol, nilai slider); cache membuat frame
/// loop tidak shaping ulang string yang sama. Bila penuh, cache
/// dikosongkan sekaligus — sederhana dan cukup untuk pola UI
/// immediate-mode, yang himpunan teks aktifnya kecil.
const MEASURE_CACHE_CAPACITY: usize = 512;

/// Pilihan font untuk pengukuran dan penggambaran teks.
///
/// `family: None` (bawaan) berarti keluarga generik sans-serif
/// sistem. `Some("Nama Keluarga")` adalah *preferensi*: bila
/// keluarga itu tidak terpasang, cosmic-text melakukan fallback
/// font seperti biasa (tidak panic, tidak kosong).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontConfig {
    /// Nama keluarga font yang diutamakan, mis. `"DejaVu Sans"`.
    pub family: Option<String>,
}

impl FontConfig {
    /// Konfigurasi dengan keluarga font tertentu.
    pub fn with_family(family: impl Into<String>) -> Self {
        Self {
            family: Some(family.into()),
        }
    }

    /// Keluarga glyphon/cosmic-text untuk konfigurasi ini.
    pub(crate) fn glyphon_family(&self) -> glyphon::Family<'_> {
        match &self.family {
            Some(name) => glyphon::Family::Name(name),
            None => glyphon::Family::SansSerif,
        }
    }
}

/// Handle bersama ke satu `FontSystem` cosmic-text.
///
/// Clone murah (satu `Arc`); semua clone menunjuk sistem font yang
/// sama persis. Interior mutability memakai `Mutex` karena
/// shaping butuh `&mut FontSystem`, sedangkan
/// [`TextMeasurer::measure`] menerima `&self` dan trait object core
/// mensyaratkan `Send`. Lock hanya dipegang selama satu shaping /
/// satu segmen render teks, tidak pernah melintasi pemanggilan
/// closure UI pengguna.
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
    /// Memuat font sistem sekali. Ini operasi yang relatif mahal
    /// (memindai font terpasang); buat satu dan clone handle-nya.
    pub fn new() -> Self {
        let font_system = glyphon::FontSystem::new();
        let has_fonts = font_system.db().faces().next().is_some();
        Self {
            inner: Arc::new(Mutex::new(font_system)),
            has_fonts,
        }
    }

    /// Apakah ada minimal satu font sistem yang dapat dipakai.
    /// `false` berarti pengukuran jatuh ke aproksimasi core dan
    /// renderer tidak akan menemukan glyph untuk digambar.
    pub fn has_fonts(&self) -> bool {
        self.has_fonts
    }

    /// Membuat measurer yang berbagi sistem font ini.
    pub fn measurer(&self, config: FontConfig) -> CosmicTextMeasurer {
        CosmicTextMeasurer::new(self.clone(), config)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, glyphon::FontSystem> {
        // Mutex poisoned hanya bila thread lain panic saat shaping;
        // pulihkan isinya daripada ikut panic — teks tidak boleh
        // menjatuhkan aplikasi (kontrak butir 4).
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

/// Membentuk buffer cosmic-text persis seperti yang digambar
/// renderer: metrik em `font_size_px`, line height
/// `font_size_px * LINE_HEIGHT_SCALE`, lebar tak dibatasi (core
/// tidak melakukan wrapping), shaping lanjutan.
///
/// Measurer memanggilnya dengan ukuran logis, renderer dengan
/// ukuran fisik (logis × `pixels_per_point`); advance cosmic-text
/// berskala linear terhadap ukuran, jadi lebar ukur logis × skala
/// sama dengan lebar gambar fisik dalam toleransi pembulatan.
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

/// Lebar advance + jumlah baris hasil shaping satu buffer.
/// Inilah angka yang sama-sama dilihat measurer dan renderer.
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

/// [`TextMeasurer`] asli berbasis cosmic-text, berbagi
/// [`SharedFontSystem`] dengan renderer glyphon.
///
/// Pasang ke core lewat `gui.set_text_measurer(measurer)` — runner
/// [`crate::app`] melakukannya otomatis. Clone berbagi cache dan
/// sistem font yang sama.
///
/// Bila tidak ada font sistem ([`SharedFontSystem::has_fonts`]
/// `false`), pengukuran jatuh ke [`ApproxTextMeasurer`] core untuk
/// lebarnya, dengan tinggi kotak baris tetap
/// `font_size * LINE_HEIGHT_SCALE` agar konsisten dengan renderer;
/// keadaan itu dapat diperiksa lewat [`Self::is_fallback`].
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
    /// Measurer di atas sistem font bersama `fonts`.
    pub fn new(fonts: SharedFontSystem, config: FontConfig) -> Self {
        Self {
            fonts,
            config,
            cache: Arc::new(Mutex::new(MeasureCache::default())),
        }
    }

    /// Measurer mandiri dengan sistem fontnya sendiri.
    ///
    /// Lebih baik memakai [`SharedFontSystem`] yang sama dengan
    /// renderer (runner melakukannya); konstruktor ini untuk
    /// pemakaian di luar runner, mis. test atau backend kustom yang
    /// hanya butuh pengukuran.
    pub fn with_system_fonts(config: FontConfig) -> Self {
        Self::new(SharedFontSystem::new(), config)
    }

    /// Apakah measurer ini jatuh ke aproksimasi core karena tidak
    /// ada font sistem yang dapat dipakai.
    pub fn is_fallback(&self) -> bool {
        !self.fonts.has_fonts()
    }

    /// Konfigurasi font measurer ini.
    pub fn config(&self) -> &FontConfig {
        &self.config
    }

    /// Handle sistem font bersama di balik measurer ini.
    pub fn font_system(&self) -> &SharedFontSystem {
        &self.fonts
    }

    /// Jumlah entri cache pengukuran saat ini (maksimum 512).
    pub fn cache_len(&self) -> usize {
        self.lock_cache().entries.len()
    }

    /// Statistik cache `(hit, miss)` sejak measurer dibuat.
    /// Clone berbagi statistik yang sama.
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
        // Shaping di luar lock cache: lock font dan lock cache
        // tidak pernah dipegang bersamaan, jadi tidak ada urutan
        // lock yang bisa deadlock dengan renderer.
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

    /// Satu sistem font untuk semua test modul ini: memuat font
    /// sistem berulang kali mahal dan tidak perlu.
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
        assert!(short.x > 0.0, "lebar harus positif: {short:?}");
        assert!(long.x > short.x, "{long:?} harus > {short:?}");
        assert!(big.x > short.x, "{big:?} harus > {short:?}");
        // Advance berskala (kurang lebih) linear terhadap ukuran:
        // inilah yang membuat ukur logis konsisten dengan gambar
        // fisik pada skala DPI berapa pun.
        assert!(
            (big.x - short.x * 2.0).abs() <= 1.0,
            "skala 2x: {} vs {}",
            big.x,
            short.x * 2.0
        );
        assert!((big.y - 32.0 * LINE_HEIGHT_SCALE).abs() < 1e-6);
    }

    #[test]
    fn proportional_widths_when_real_font_available() {
        let m = measurer();
        if m.is_fallback() {
            // Mesin tanpa font: aproksimasi core memang memberi
            // lebar sama per karakter; jangan pura-pura proporsional.
            assert_eq!(m.measure("iiii", 16.0).x, m.measure("WWWW", 16.0).x);
            return;
        }
        // Font asli proporsional: 'i' jauh lebih sempit dari 'W'.
        // Aproksimasi lama memberi keduanya lebar yang sama.
        let narrow = m.measure("iiii", 16.0).x;
        let wide = m.measure("WWWW", 16.0).x;
        assert!(wide > narrow * 1.5, "W={wide} i={narrow}");
    }

    #[test]
    fn measure_matches_shaped_buffer_width() {
        // Bukti konsistensi ukur vs gambar: lebar measurer sama
        // dengan line_w buffer yang dibentuk helper shaping yang
        // sama dengan renderer, pada ukuran logis maupun fisik.
        let fonts = shared();
        let m = fonts.measurer(FontConfig::default());
        if m.is_fallback() {
            return; // tidak ada glyph untuk dibandingkan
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
            // Baseline berada di dalam kotak baris yang dilaporkan.
            for run in buffer.layout_runs() {
                assert!(run.line_top >= 0.0);
                assert!(
                    run.line_y > run.line_top && run.line_y <= measured.y + 0.01,
                    "baseline {} di luar kotak {}",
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
        // Ukuran berbeda adalah entri berbeda.
        let _ = m.measure("Tombol", 20.0);
        assert_eq!(m.cache_stats().1, 2);
        // Cache tidak tumbuh tanpa batas walau teks unik terus datang.
        for i in 0..(MEASURE_CACHE_CAPACITY + 50) {
            let _ = m.measure(&format!("teks unik {i}"), 16.0);
        }
        assert!(m.cache_len() <= MEASURE_CACHE_CAPACITY);
    }

    #[test]
    fn fallback_measurer_uses_core_approximation() {
        // Sistem font kosong yang dipaksa: has_fonts false tanpa
        // bergantung pada mesin test benar-benar tanpa font.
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
