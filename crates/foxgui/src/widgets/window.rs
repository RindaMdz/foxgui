//! Widget window/panel: title bar yang dapat diseret, latar, clipping
//! konten, dan scroll vertikal dengan roda mouse.
//!
//! Dua gaya pemakaian:
//!
//! ```no_run
//! # use foxgui::{FoxGui, Input};
//! # let mut gui = FoxGui::new();
//! # gui.begin_frame(Input::default());
//! // Gaya begin/end (seperti contoh di README):
//! if gui.window("Demo").begin() {
//!     gui.label("Halo");
//!     gui.window_end();
//! }
//! // Gaya closure (tidak bisa lupa menutup):
//! gui.window("Demo 2").show(|gui| {
//!     gui.label("Halo lagi");
//! });
//! # let _ = gui.end_frame();
//! ```

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::{Rect, Vec2};
use crate::id::split_label;
use crate::input::MouseButton;
use crate::layout::{Direction, LayoutFrame};

/// Ukuran window bawaan.
const DEFAULT_SIZE: Vec2 = Vec2::new(340.0, 260.0);
/// Piksel konten yang digeser per satu satuan `scroll_delta`.
const SCROLL_PIXELS_PER_UNIT: f32 = 24.0;

/// Builder window yang dikembalikan [`FoxGui::window`].
/// Dikonsumsi oleh [`WindowBuilder::begin`] atau [`WindowBuilder::show`];
/// membuangnya tanpa salah satu dari keduanya tidak menggambar apa pun,
/// jadi compiler memperingatkan lewat `#[must_use]`.
#[derive(Debug)]
#[must_use = "WindowBuilder tidak menggambar apa pun sampai begin() atau show() dipanggil"]
pub struct WindowBuilder<'a> {
    gui: &'a mut FoxGui,
    title: String,
    position: Option<Vec2>,
    size: Option<Vec2>,
}

impl<'a> WindowBuilder<'a> {
    /// Posisi eksplisit window. Bila diberikan, posisi ini dipakai apa
    /// adanya setiap frame (seret title bar tidak akan bertahan).
    /// Tanpa ini, posisi awal berjenjang dan dapat diseret pengguna.
    pub fn position(mut self, position: Vec2) -> Self {
        self.position = Some(position);
        self
    }

    /// Ukuran eksplisit window.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    /// Membuka window. Mengembalikan `true` bila konten harus digambar
    /// (selalu `true` saat ini; disiapkan untuk collapse/close nanti).
    ///
    /// **Kontrak `false`** (mengikat sejak sekarang, sebelum ada jalur
    /// yang mengembalikannya): `false` berarti window tidak dibuka —
    /// tidak ada layout, clip, scope ID, atau state window yang
    /// didorong, konten tidak boleh digambar, dan
    /// [`FoxGui::window_end`] **tidak boleh** dipanggil. Karena itu pola
    /// resmi menaruh `window_end()` *di dalam* `if begin() { ... }`:
    ///
    /// ```no_run
    /// # use foxgui::{FoxGui, Input};
    /// # let mut gui = FoxGui::new();
    /// # gui.begin_frame(Input::default());
    /// if gui.window("Demo").begin() {
    ///     gui.label("Halo");
    ///     gui.window_end();
    /// }
    /// # let _ = gui.end_frame();
    /// ```
    ///
    /// # Panics
    ///
    /// Panic bila dipanggil di luar frame.
    pub fn begin(self) -> bool {
        let Self {
            gui,
            title,
            position,
            size,
        } = self;
        gui.begin_window(&title, position, size)
    }

    /// Membuka window, menjalankan closure konten, lalu menutupnya.
    ///
    /// Mengembalikan hasil closure, atau `None` bila window tidak
    /// dibuka (`begin()` mengembalikan `false`; closure tidak
    /// dijalankan dan tidak ada yang perlu ditutup).
    ///
    /// # Panics
    ///
    /// Panic bila dipanggil di luar frame.
    pub fn show<R>(self, content: impl FnOnce(&mut FoxGui) -> R) -> Option<R> {
        let Self {
            gui,
            title,
            position,
            size,
        } = self;
        if gui.begin_window(&title, position, size) {
            let result = content(gui);
            gui.window_end();
            Some(result)
        } else {
            None
        }
    }
}

impl FoxGui {
    /// Memulai builder window berjudul `title`.
    pub fn window(&mut self, title: &str) -> WindowBuilder<'_> {
        WindowBuilder {
            gui: self,
            title: title.to_string(),
            position: None,
            size: None,
        }
    }

    /// Menutup window terakhir yang dibuka dengan `begin()` yang
    /// mengembalikan `true`.
    ///
    /// # Panics
    ///
    /// Panic di luar frame, atau bila tidak ada window yang sedang
    /// terbuka pada frame ini (termasuk setelah `begin()` yang
    /// mengembalikan `false` — lihat kontraknya di
    /// [`WindowBuilder::begin`]).
    pub fn window_end(&mut self) {
        self.assert_frame_active("window_end");
        assert!(
            self.pop_window_context().is_some(),
            "FoxGui: window_end tanpa window yang terbuka pada frame ini"
        );
        self.pop_layout_frame();
        self.pop_clip();
        self.pop_id();
    }

    pub(crate) fn begin_window(
        &mut self,
        title: &str,
        position: Option<Vec2>,
        size: Option<Vec2>,
    ) -> bool {
        self.ensure_layout();
        let (display, _) = split_label(title);
        let id = self.make_id(title);
        let size = size.unwrap_or(DEFAULT_SIZE);
        let title_height = self.style().frame_height() + 4.0;

        // Posisi: eksplisit menang; selain itu pakai posisi tersimpan
        // (hasil seretan pengguna), atau posisi awal berjenjang.
        let cascade = 20.0 + 24.0 * self.open_window_count() as f32;
        let mut pos =
            {
                let state = self.state_mut().windows.entry(id).or_insert_with(|| {
                    crate::state::WindowState {
                        pos: Vec2::new(cascade, cascade),
                        scroll_y: 0.0,
                    }
                });
                if let Some(explicit) = position {
                    state.pos = explicit;
                }
                state.pos
            };

        // Seret title bar untuk memindahkan window. Title bar berinteraksi
        // sebagai milik window ini sendiri untuk gating oklusi, karena
        // window belum masuk window stack pada titik ini.
        let title_rect = Rect::new(pos, Vec2::new(size.x, title_height));
        let title_response = self.interact_in_window(id, title_rect, Some(id));
        if title_response.hovered() && self.input().is_mouse_pressed(MouseButton::Left) {
            self.state_mut().window_drag_offset = Some(self.input().mouse_pos - pos);
        }
        if self.is_active(id) && self.input().is_mouse_down(MouseButton::Left) {
            if let Some(offset) = self.state().window_drag_offset {
                pos = self.input().mouse_pos - offset;
                if let Some(state) = self.state_mut().windows.get_mut(&id) {
                    state.pos = pos;
                }
            }
        }
        if self.input().is_mouse_released(MouseButton::Left) {
            self.state_mut().window_drag_offset = None;
        }

        let rect = Rect::new(pos, size);

        // Scroll konten saat mouse di atas window — hanya bila window ini
        // yang teratas di bawah mouse, agar window yang tertutup window
        // lain tidak ikut bergulir.
        let scroll_delta = self.input().scroll_delta.y;
        if scroll_delta != 0.0
            && rect.contains(self.input().mouse_pos)
            && self.mouse_reaches(Some(id))
        {
            if let Some(state) = self.state_mut().windows.get_mut(&id) {
                state.scroll_y = (state.scroll_y + scroll_delta * SCROLL_PIXELS_PER_UNIT).max(0.0);
            }
        }
        let scroll_y = self
            .state()
            .windows
            .get(&id)
            .map(|state| state.scroll_y)
            .unwrap_or(0.0);

        // Catat rect final (setelah kemungkinan seretan frame ini) untuk
        // gating oklusi dan wants_mouse_input.
        self.register_window(id, rect);

        // Window menempati ruang di layout induk agar widget sesudahnya
        // diletakkan di bawahnya, walaupun posisi gambarnya absolut.
        let _ = self.allocate(size);

        // --- Gambar latar + title bar ---
        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect,
            color: colors.window_bg,
            rounding: self.style().rounding,
            border_width: self.style().border_width,
            border_color: colors.border,
        });
        self.draw(DrawCommand::Rect {
            rect: Rect::new(pos, Vec2::new(size.x, title_height)),
            color: colors.title_bg,
            rounding: self.style().rounding,
            border_width: 0.0,
            border_color: crate::style::Color::TRANSPARENT,
        });
        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: Vec2::new(
                    pos.x + self.style().window_padding.x,
                    pos.y + (title_height - self.measure_text(display).y) * 0.5,
                ),
                text: display.to_string(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }

        // --- Siapkan area konten: clip + scope ID + layout vertikal ---
        let padding = self.style().window_padding;
        let content_rect = Rect::new(
            Vec2::new(pos.x, pos.y + title_height),
            Vec2::new(size.x, (size.y - title_height).max(0.0)),
        );
        self.push_clip(content_rect);
        self.push_id(title);
        let content_cursor = Vec2::new(
            pos.x + padding.x,
            pos.y + title_height + padding.y - scroll_y,
        );
        let content_width = (size.x - padding.x * 2.0).max(0.0);
        self.push_layout_frame(LayoutFrame::new(
            Direction::Vertical,
            content_cursor,
            content_width,
        ));
        self.push_window_context(id);
        true
    }
}
