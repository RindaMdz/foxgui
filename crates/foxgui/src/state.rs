//! State internal GUI yang bertahan antar-frame.
//!
//! Dalam immediate-mode GUI, *nilai* widget (bool checkbox, angka slider,
//! string input) dimiliki aplikasi. Yang disimpan library hanyalah state
//! interaksi yang tidak dimiliki aplikasi: widget mana yang sedang
//! di-hover/ditekan/fokus, posisi kursor teks, dan posisi window yang
//! digeser pengguna.
//!
//! ## Umur state: last-seen frame
//!
//! Setiap widget interaktif mencatat frame terakhir ia terlihat
//! (`last_seen`). Di akhir frame, `active`/`focused` yang widgetnya
//! tidak terlihat pada frame itu dibersihkan — UI kondisional (widget
//! yang hilang saat ditekan/fokus) tidak boleh membuat interaksi macet
//! selamanya. State persisten per-widget (posisi/scroll window, kursor
//! teks) dipertahankan selama [`STATE_RETENTION_FRAMES`] frame setelah
//! terakhir terlihat, agar window yang disembunyikan sebentar mengingat
//! posisinya, lalu dibersihkan agar label dinamis tidak membocorkan
//! memori sepanjang umur aplikasi.

use std::collections::HashMap;

use crate::geometry::{Rect, Vec2};
use crate::id::Id;

/// Berapa frame state persisten widget/window dipertahankan setelah
/// terakhir terlihat, sebelum dibersihkan di `end_frame`.
/// 3600 frame ≈ 60 detik pada 60 fps.
pub(crate) const STATE_RETENTION_FRAMES: u64 = 3600;

/// State persisten satu window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowState {
    pub pos: Vec2,
    /// Ukuran hasil resize pengguna (atau ukuran awal).
    pub size: Vec2,
    pub scroll_y: f32,
    /// Apakah konten disembunyikan (hanya title bar yang tampil).
    pub collapsed: bool,
    /// Tinggi konten terukur frame terakhir window terbuka penuh,
    /// termasuk padding atas+bawah. Dasar batas scroll dan
    /// geometri scrollbar frame berikutnya.
    pub content_height: f32,
}

/// Lebar track scrollbar vertikal window.
pub(crate) const SCROLLBAR_WIDTH: f32 = 12.0;
/// Tinggi minimum thumb scrollbar.
const SCROLLBAR_MIN_THUMB: f32 = 24.0;

/// Geometri track/thumb scrollbar untuk scroll tertentu.
/// `rect` adalah rect window yang tampil, `content_height` tinggi
/// konten terukur (termasuk padding), `viewport_height` tinggi area
/// konten yang terlihat.
pub(crate) fn scrollbar_geom(
    rect: Rect,
    title_height: f32,
    content_height: f32,
    viewport_height: f32,
    scroll_y: f32,
) -> ScrollbarGeom {
    let track = Rect::new(
        Vec2::new(
            rect.min.x + rect.width() - SCROLLBAR_WIDTH - 2.0,
            rect.min.y + title_height + 2.0,
        ),
        Vec2::new(SCROLLBAR_WIDTH, (viewport_height - 4.0).max(0.0)),
    );
    let max_scroll = (content_height - viewport_height).max(0.0);
    let thumb_height = if content_height > 0.0 {
        (track.height() * viewport_height / content_height)
            .clamp(SCROLLBAR_MIN_THUMB.min(track.height()), track.height())
    } else {
        track.height()
    };
    let travel = (track.height() - thumb_height).max(0.0);
    let fraction = if max_scroll > 0.0 {
        (scroll_y / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb = Rect::new(
        Vec2::new(track.min.x, track.min.y + travel * fraction),
        Vec2::new(SCROLLBAR_WIDTH, thumb_height),
    );
    ScrollbarGeom { track, thumb }
}

/// Geometri scrollbar vertikal satu window pada frame aktif.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScrollbarGeom {
    pub track: Rect,
    pub thumb: Rect,
}

/// Window yang sedang terbuka pada frame aktif. Disimpan sebagai stack
/// agar `window_end` (dan penutupan otomatis di `end_frame`) tahu
/// geometri, status collapse, dan scrollbar yang harus difinalisasi.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowFrame {
    pub id: Id,
    /// Rect yang benar-benar tampil (tinggi = title bar saat collapsed).
    pub rect: Rect,
    pub title_height: f32,
    pub collapsed: bool,
    /// Window ini berada di dalam window collapsed: tidak digambar,
    /// tidak interaktif, tetapi begin/end tetap seimbang.
    pub suppressed: bool,
    /// Padding konten saat window dimulai.
    pub padding: Vec2,
    /// Scroll yang dipakai frame ini.
    pub scroll_y: f32,
    /// Scrollbar yang perlu digambar di akhir window, bila ada.
    pub scrollbar: Option<ScrollbarGeom>,
    /// Scrollbar sedang di-hover/diseret (untuk warna thumb).
    pub scrollbar_hot: bool,
    pub scrollbar_active: bool,
}

/// Seluruh state internal [`crate::FoxGui`]. Tidak ada global state:
/// setiap instance `FoxGui` memiliki `GuiState`-nya sendiri.
#[derive(Debug, Default)]
pub(crate) struct GuiState {
    /// Widget di bawah mouse pada frame ini.
    pub hot: Option<Id>,
    /// Widget yang sedang ditekan/diseret (mouse ditahan).
    pub active: Option<Id>,
    /// Widget yang memegang fokus keyboard.
    pub focused: Option<Id>,
    /// Posisi kursor (indeks byte) per input teks.
    pub text_cursors: HashMap<Id, usize>,
    /// Posisi dan scroll per window.
    pub windows: HashMap<Id, WindowState>,
    /// Offset drag saat title bar window mulai diseret
    /// (posisi mouse relatif terhadap sudut window).
    pub window_drag_offset: Option<Vec2>,
    /// Drag resize yang sedang berjalan:
    /// (id zona resize, posisi mouse awal, ukuran window awal,
    /// ubah lebar, ubah tinggi).
    pub window_resize_drag: Option<(Id, Vec2, Vec2, bool, bool)>,
    /// Drag thumb scrollbar yang sedang berjalan:
    /// (id scrollbar, offset mouse dari tepi atas thumb).
    pub scrollbar_drag: Option<(Id, f32)>,
    /// Tekanan title bar terakhir untuk deteksi klik ganda collapse:
    /// (id window, waktu elapsed, posisi mouse).
    pub last_title_press: Option<(Id, f32, Vec2)>,
    /// Slider yang drag-nya dimulai di atas track (bukan labelnya).
    /// Hanya slider ini yang nilainya mengikuti mouse.
    pub slider_drag_id: Option<Id>,
    /// Frame terakhir setiap widget interaktif terlihat.
    pub last_seen: HashMap<Id, u64>,
}

impl GuiState {
    /// Mencatat bahwa widget `id` terlihat pada frame `frame`.
    pub fn mark_seen(&mut self, id: Id, frame: u64) {
        self.last_seen.insert(id, frame);
    }

    fn seen_in(&self, id: Id, frame: u64) -> bool {
        self.last_seen.get(&id) == Some(&frame)
    }

    /// Membersihkan `active`/`focused` yang widgetnya tidak terlihat
    /// pada frame `frame` (baru saja berakhir), dan membuang state
    /// persisten yang sudah melewati masa retensi.
    pub fn end_frame_cleanup(&mut self, frame: u64) {
        if let Some(active) = self.active {
            if !self.seen_in(active, frame) {
                self.active = None;
                // Drag window yang widgetnya hilang ikut dibatalkan,
                // agar offset lama tidak menempel ke drag berikutnya.
                self.window_drag_offset = None;
                self.window_resize_drag = None;
                self.scrollbar_drag = None;
                self.slider_drag_id = None;
            }
        }
        if let Some(focused) = self.focused {
            if !self.seen_in(focused, frame) {
                self.focused = None;
            }
        }

        let last_seen = &self.last_seen;
        let retained = |id: &Id| {
            last_seen
                .get(id)
                .is_some_and(|seen| frame.saturating_sub(*seen) <= STATE_RETENTION_FRAMES)
        };
        self.windows.retain(|id, _| retained(id));
        self.text_cursors.retain(|id, _| retained(id));
        self.last_seen
            .retain(|_, seen| frame.saturating_sub(*seen) <= STATE_RETENTION_FRAMES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> Id {
        Id::derive(Id::ROOT, name)
    }

    #[test]
    fn active_and_focus_cleared_when_widget_missing() {
        let mut state = GuiState::default();
        let button = id("tombol");
        let field = id("field");
        state.active = Some(button);
        state.focused = Some(field);
        state.window_drag_offset = Some(Vec2::new(1.0, 2.0));
        state.mark_seen(button, 1);
        state.mark_seen(field, 1);

        // Frame 2: keduanya hilang.
        state.end_frame_cleanup(2);
        assert_eq!(state.active, None);
        assert_eq!(state.focused, None);
        assert_eq!(state.window_drag_offset, None);
    }

    #[test]
    fn active_and_focus_kept_while_widget_visible() {
        let mut state = GuiState::default();
        let button = id("tombol");
        state.active = Some(button);
        state.focused = Some(button);
        state.mark_seen(button, 7);
        state.end_frame_cleanup(7);
        assert_eq!(state.active, Some(button));
        assert_eq!(state.focused, Some(button));
    }

    #[test]
    fn persistent_state_collected_after_retention() {
        let mut state = GuiState::default();
        let window = id("window");
        state.windows.insert(
            window,
            WindowState {
                pos: Vec2::new(10.0, 10.0),
                size: Vec2::new(340.0, 260.0),
                scroll_y: 0.0,
                collapsed: false,
                content_height: 0.0,
            },
        );
        state.text_cursors.insert(window, 3);
        state.mark_seen(window, 1);

        // Masih dalam masa retensi: dipertahankan.
        state.end_frame_cleanup(1 + STATE_RETENTION_FRAMES);
        assert!(state.windows.contains_key(&window));
        assert!(state.text_cursors.contains_key(&window));

        // Lewat masa retensi: dibersihkan, termasuk catatan last-seen.
        state.end_frame_cleanup(2 + STATE_RETENTION_FRAMES);
        assert!(!state.windows.contains_key(&window));
        assert!(!state.text_cursors.contains_key(&window));
        assert!(!state.last_seen.contains_key(&window));
    }
}
