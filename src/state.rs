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

use crate::geometry::Vec2;
use crate::id::Id;

/// Berapa frame state persisten widget/window dipertahankan setelah
/// terakhir terlihat, sebelum dibersihkan di `end_frame`.
/// 3600 frame ≈ 60 detik pada 60 fps.
pub(crate) const STATE_RETENTION_FRAMES: u64 = 3600;

/// State persisten satu window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowState {
    pub pos: Vec2,
    pub scroll_y: f32,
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
                scroll_y: 0.0,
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
