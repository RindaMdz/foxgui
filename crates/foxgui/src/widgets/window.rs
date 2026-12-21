//! Widget window/panel: title bar yang dapat diseret, collapse,
//! resize dari tepi/sudut, clipping konten, dan scrollbar vertikal.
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
//!
//! ## Interaksi window
//!
//! - **Pindah**: seret title bar. Posisi di-clamp agar title bar
//!   selalu dapat diraih kembali di dalam area gambar.
//! - **Collapse**: klik tombol chevron di kanan title bar, atau klik
//!   ganda title bar. Saat collapsed hanya title bar yang tampil;
//!   `begin()` tetap mengembalikan `true`, `window_end()` tetap
//!   wajib, dan konten yang dibangun di dalamnya tidak digambar dan
//!   tidak interaktif. State collapse persisten per Id window dan
//!   dapat diatur programatik lewat
//!   [`WindowBuilder::collapsed`]/[`WindowBuilder::default_collapsed`]
//!   serta [`FoxGui::set_window_collapsed`].
//! - **Resize**: seret tepi kanan, tepi bawah, atau sudut
//!   kanan-bawah. Ukuran persisten per Id window dengan batas
//!   minimum [`MIN_WINDOW_SIZE`]; bentuk kursor mengikuti zona yang
//!   di-hover lewat `DrawData::mouse_cursor`. Saat collapsed hanya
//!   lebar yang dapat diubah.
//! - **Scroll**: roda mouse di atas window teratas, atau scrollbar
//!   vertikal yang tampil saat konten melebihi area konten — thumb
//!   dapat diseret, klik track melompat satu halaman. Scroll selalu
//!   di-clamp ke batas konten; konten yang muat tidak dapat digulir
//!   dan tidak menampilkan scrollbar.
//!
//! [`WindowBuilder::position`]/[`WindowBuilder::size`] adalah nilai
//! eksplisit yang dipakai apa adanya setiap frame (seretan pengguna
//! tidak bertahan); pakai
//! [`WindowBuilder::initial_position`]/[`WindowBuilder::initial_size`]
//! untuk nilai awal saja yang kemudian dimiliki pengguna.

use crate::context::FoxGui;
use crate::draw::{DrawCommand, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::id::{split_label, Id};
use crate::input::MouseButton;
use crate::layout::{Direction, LayoutFrame};
use crate::state::{scrollbar_geom, WindowFrame, WindowState, SCROLLBAR_WIDTH};

/// Ukuran window bawaan.
const DEFAULT_SIZE: Vec2 = Vec2::new(340.0, 260.0);
/// Ukuran minimum window hasil resize.
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(160.0, 90.0);
/// Piksel konten yang digeser per satu satuan `scroll_delta`.
const SCROLL_PIXELS_PER_UNIT: f32 = 24.0;
/// Setengah ketebalan zona resize tepi (zona membentang sejauh ini
/// ke dalam dan ke luar border window).
const RESIZE_GRIP_HALF: f32 = 4.0;
/// Jarak waktu maksimum dua tekanan title bar agar dihitung klik ganda.
const DOUBLE_CLICK_SECONDS: f32 = 0.4;
/// Jarak posisi maksimum dua tekanan title bar untuk klik ganda.
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;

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
    initial_position: Option<Vec2>,
    initial_size: Option<Vec2>,
    collapsed: Option<bool>,
    default_collapsed: bool,
}

impl<'a> WindowBuilder<'a> {
    /// Posisi eksplisit window. Bila diberikan, posisi ini dipakai apa
    /// adanya setiap frame (seret title bar tidak akan bertahan).
    /// Tanpa ini, posisi awal berjenjang dan dapat diseret pengguna.
    pub fn position(mut self, position: Vec2) -> Self {
        self.position = Some(position);
        self
    }

    /// Ukuran eksplisit window, dipakai apa adanya setiap frame
    /// (resize pengguna tidak akan bertahan). Untuk ukuran awal saja
    /// gunakan [`WindowBuilder::initial_size`].
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    /// Posisi awal window, hanya dipakai saat window pertama kali
    /// muncul; sesudah itu posisi dimiliki pengguna (dapat diseret).
    pub fn initial_position(mut self, position: Vec2) -> Self {
        self.initial_position = Some(position);
        self
    }

    /// Ukuran awal window, hanya dipakai saat window pertama kali
    /// muncul; sesudah itu ukuran dimiliki pengguna (dapat di-resize).
    pub fn initial_size(mut self, size: Vec2) -> Self {
        self.initial_size = Some(size);
        self
    }

    /// Mengatur status collapsed secara programatik setiap frame
    /// (mode terkendali): nilai ini ditegakkan kembali tiap frame,
    /// jadi klik chevron/klik ganda pengguna hanya berlaku satu
    /// frame. Untuk nilai awal saja gunakan
    /// [`WindowBuilder::default_collapsed`].
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = Some(collapsed);
        self
    }

    /// Status collapsed awal, hanya dipakai saat window pertama kali
    /// muncul; sesudah itu pengguna yang mengendalikan lewat chevron
    /// atau klik ganda title bar.
    pub fn default_collapsed(mut self, collapsed: bool) -> Self {
        self.default_collapsed = collapsed;
        self
    }

    /// Membuka window. Mengembalikan `true` bila konten harus
    /// dibangun — termasuk saat window collapsed: konten tetap
    /// dibangun oleh kode aplikasi tetapi tidak digambar dan tidak
    /// interaktif, dan [`FoxGui::window_end`] tetap wajib dipanggil.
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
            initial_position,
            initial_size,
            collapsed,
            default_collapsed,
        } = self;
        gui.begin_window(
            &title,
            WindowOptions {
                position,
                size,
                initial_position,
                initial_size,
                collapsed,
                default_collapsed,
            },
        )
    }

    /// Membuka window, menjalankan closure konten, lalu menutupnya.
    ///
    /// Mengembalikan hasil closure, atau `None` bila window tidak
    /// dibuka (`begin()` mengembalikan `false`; closure tidak
    /// dijalankan dan tidak ada yang perlu ditutup). Saat window
    /// collapsed closure tetap dijalankan, tetapi widget di dalamnya
    /// tidak digambar dan tidak interaktif.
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
            initial_position,
            initial_size,
            collapsed,
            default_collapsed,
        } = self;
        if gui.begin_window(
            &title,
            WindowOptions {
                position,
                size,
                initial_position,
                initial_size,
                collapsed,
                default_collapsed,
            },
        ) {
            let result = content(gui);
            gui.window_end();
            Some(result)
        } else {
            None
        }
    }
}

/// Opsi builder yang diteruskan ke `begin_window`.
pub(crate) struct WindowOptions {
    position: Option<Vec2>,
    size: Option<Vec2>,
    initial_position: Option<Vec2>,
    initial_size: Option<Vec2>,
    collapsed: Option<bool>,
    default_collapsed: bool,
}

impl FoxGui {
    /// Memulai builder window berjudul `title`.
    pub fn window(&mut self, title: &str) -> WindowBuilder<'_> {
        WindowBuilder {
            gui: self,
            title: title.to_string(),
            position: None,
            size: None,
            initial_position: None,
            initial_size: None,
            collapsed: None,
            default_collapsed: false,
        }
    }

    /// Apakah window berjudul `title` (di scope Id saat ini) sedang
    /// collapsed. `false` bila window belum pernah muncul.
    pub fn is_window_collapsed(&self, title: &str) -> bool {
        let id = self.make_id(title);
        self.state()
            .windows
            .get(&id)
            .is_some_and(|state| state.collapsed)
    }

    /// Mengatur status collapsed window berjudul `title` (di scope Id
    /// saat ini) secara programatik. Berlaku mulai frame berikutnya
    /// window itu dibangun; window yang belum pernah muncul mengingat
    /// nilai ini sebagai status awalnya.
    pub fn set_window_collapsed(&mut self, title: &str, collapsed: bool) {
        let id = self.make_id(title);
        let cascade = 20.0 + 24.0 * (self.known_window_count() % 8) as f32;
        let state = self.state_mut().windows.entry(id).or_insert(WindowState {
            pos: Vec2::new(cascade, cascade),
            size: DEFAULT_SIZE,
            scroll_y: 0.0,
            collapsed,
            content_height: 0.0,
        });
        state.collapsed = collapsed;
    }

    /// Menutup window terakhir yang dibuka dengan `begin()` yang
    /// mengembalikan `true` (termasuk window collapsed).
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
            self.open_window_count() > 0,
            "FoxGui: window_end tanpa window yang terbuka pada frame ini"
        );
        self.close_window();
    }

    pub(crate) fn begin_window(&mut self, title: &str, options: WindowOptions) -> bool {
        self.ensure_layout();
        let parent_suppressed = self.is_suppressed();
        let (display, _) = split_label(title);
        let id = self.make_id(title);
        let title_height = self.style().frame_height() + 4.0;
        let mouse = self.input().mouse_pos;
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let down = self.input().is_mouse_down(MouseButton::Left);
        let released = self.input().is_mouse_released(MouseButton::Left);

        // --- State persisten: posisi, ukuran, collapse, scroll ---
        // Cascade dari jumlah window yang sudah dikenal, bukan yang
        // sedang terbuka, agar window berurutan tidak bertumpuk persis
        // di titik yang sama (S4).
        let cascade = 20.0 + 24.0 * (self.known_window_count() % 8) as f32;
        let (mut pos, mut size, mut collapsed, content_height) = {
            let state = self.state_mut().windows.entry(id).or_insert(WindowState {
                pos: options
                    .initial_position
                    .unwrap_or(Vec2::new(cascade, cascade)),
                size: options.initial_size.unwrap_or(DEFAULT_SIZE),
                scroll_y: 0.0,
                collapsed: options.default_collapsed,
                content_height: 0.0,
            });
            if let Some(explicit) = options.position {
                state.pos = explicit;
            }
            if let Some(explicit) = options.size {
                state.size = explicit;
            }
            if let Some(controlled) = options.collapsed {
                state.collapsed = controlled;
            }
            state.size = sanitize_window_size(state.size);
            (state.pos, state.size, state.collapsed, state.content_height)
        };

        if parent_suppressed {
            // Window di dalam window collapsed: tidak digambar, tidak
            // interaktif, tidak didaftarkan untuk oklusi. Stack tetap
            // didorong agar begin/end seimbang.
            let rect = Rect::new(pos, Vec2::new(size.x, title_height));
            self.push_clip(rect);
            self.push_id(title);
            self.push_layout_frame(LayoutFrame::new(Direction::Vertical, pos, size.x));
            self.push_window_context(WindowFrame {
                id,
                rect,
                title_height,
                collapsed,
                suppressed: true,
                padding: self.style().window_padding,
                scroll_y: 0.0,
                scrollbar: None,
                scrollbar_hot: false,
                scrollbar_active: false,
            });
            return true;
        }

        let visible_height = if collapsed { title_height } else { size.y };
        let rect_now = Rect::new(pos, Vec2::new(size.x, visible_height));
        let viewport_height = (size.y - title_height).max(0.0);
        let max_scroll = (content_height - viewport_height).max(0.0);
        let scrollbar = if !collapsed && max_scroll > 0.0 {
            Some(scrollbar_geom(
                rect_now,
                title_height,
                content_height,
                viewport_height,
                self.scroll_of(id).clamp(0.0, max_scroll),
            ))
        } else {
            None
        };

        // --- Interaksi chrome, sebelum konten ---
        // Urutan prioritas hit-test (first-wins): sudut resize,
        // scrollbar, tepi resize, tombol collapse, title bar. Semua
        // diinteraksikan di sini agar menang atas widget konten yang
        // tumpang tindih di dekat tepi.
        let corner_id = Id::derive(id, "##resize-corner");
        let right_id = Id::derive(id, "##resize-right");
        let bottom_id = Id::derive(id, "##resize-bottom");
        let scrollbar_id = Id::derive(id, "##scrollbar");
        let collapse_id = Id::derive(id, "##collapse");

        let right = pos.x + size.x;
        let bottom = pos.y + visible_height;
        let grip = RESIZE_GRIP_HALF;
        let corner_rect = Rect::from_xywh(
            right - grip * 2.0,
            bottom - grip * 2.0,
            grip * 3.0,
            grip * 3.0,
        );
        let right_rect = Rect::from_xywh(
            right - grip,
            pos.y,
            grip * 2.0,
            (visible_height - grip * 2.0).max(0.0),
        );
        let bottom_rect = Rect::from_xywh(
            pos.x,
            bottom - grip,
            (size.x - grip * 2.0).max(0.0),
            grip * 2.0,
        );

        // Zona resize: sudut, lalu scrollbar, lalu tepi. Saat
        // collapsed hanya lebar yang dapat diubah.
        let mut resize_hover: Option<MouseCursor> = None;
        if !collapsed {
            let corner = self.interact_in_window(corner_id, corner_rect, Some(id));
            if corner.hovered() || self.is_active(corner_id) {
                resize_hover = Some(MouseCursor::ResizeDiagonal);
            }
            self.update_resize_drag(corner_id, true, true, mouse, pressed, down, &mut size);
        }

        // Scrollbar: drag thumb / klik track lompat halaman.
        let mut scrollbar_hot = false;
        let mut scrollbar_active = false;
        if let Some(geom) = scrollbar {
            let response = self.interact_in_window(scrollbar_id, geom.track, Some(id));
            scrollbar_hot = response.hovered();
            scrollbar_active = self.is_active(scrollbar_id);
            if response.hovered() && pressed {
                if geom.thumb.contains(mouse) {
                    self.state_mut().scrollbar_drag =
                        Some((scrollbar_id, mouse.y - geom.thumb.min.y));
                } else {
                    // Klik track: lompat satu halaman ke arah klik.
                    let delta = if mouse.y < geom.thumb.min.y {
                        -viewport_height
                    } else {
                        viewport_height
                    };
                    self.set_scroll(id, self.scroll_of(id) + delta, max_scroll);
                }
            }
            if self.is_active(scrollbar_id) && down {
                if let Some((drag_id, grab_offset)) = self.state().scrollbar_drag {
                    if drag_id == scrollbar_id {
                        let travel = (geom.track.height() - geom.thumb.height()).max(0.0);
                        if travel > 0.0 {
                            let fraction = ((mouse.y - grab_offset - geom.track.min.y) / travel)
                                .clamp(0.0, 1.0);
                            self.set_scroll(id, fraction * max_scroll, max_scroll);
                        }
                    }
                }
            }
            if released {
                self.state_mut().scrollbar_drag = None;
            }
        }

        let right_resp = self.interact_in_window(right_id, right_rect, Some(id));
        if resize_hover.is_none() && (right_resp.hovered() || self.is_active(right_id)) {
            resize_hover = Some(MouseCursor::ResizeHorizontal);
        }
        self.update_resize_drag(right_id, true, false, mouse, pressed, down, &mut size);
        if !collapsed {
            let bottom_resp = self.interact_in_window(bottom_id, bottom_rect, Some(id));
            if resize_hover.is_none() && (bottom_resp.hovered() || self.is_active(bottom_id)) {
                resize_hover = Some(MouseCursor::ResizeVertical);
            }
            self.update_resize_drag(bottom_id, false, true, mouse, pressed, down, &mut size);
        }
        if let Some(cursor) = resize_hover {
            self.request_cursor(cursor);
        }
        size = sanitize_window_size(size);

        // Tombol collapse (chevron) di kanan title bar, agar area
        // seret title di kiri dan judul tidak terganggu.
        let button_size = (title_height - 12.0).max(8.0);
        let collapse_rect = Rect::new(
            Vec2::new(
                pos.x + size.x - 6.0 - button_size,
                pos.y + (title_height - button_size) * 0.5,
            ),
            Vec2::new(button_size, button_size),
        );
        let collapse_response = self.interact_in_window(collapse_id, collapse_rect, Some(id));
        if collapse_response.clicked() {
            collapsed = !collapsed;
        }

        // Title bar: seret untuk pindah, klik ganda untuk collapse.
        // Tombol collapse yang di-hover sudah memenangkan hot frame
        // ini, jadi title bar tidak ikut hover/aktif di atasnya.
        let title_rect = Rect::new(pos, Vec2::new(size.x, title_height));
        let title_response = self.interact_in_window(id, title_rect, Some(id));
        if title_response.hovered() && pressed {
            let now = self.elapsed_time();
            let is_double = matches!(
                self.state().last_title_press,
                Some((prev_id, prev_time, prev_pos))
                    if prev_id == id
                        && now - prev_time <= DOUBLE_CLICK_SECONDS
                        && (mouse - prev_pos).x.abs() <= DOUBLE_CLICK_DISTANCE
                        && (mouse - prev_pos).y.abs() <= DOUBLE_CLICK_DISTANCE
            );
            if is_double {
                collapsed = !collapsed;
                self.state_mut().last_title_press = None;
                self.state_mut().window_drag_offset = None;
                // Batalkan drag: tekanan kedua adalah perintah
                // collapse, bukan awal seretan.
                if self.is_active(id) {
                    self.state_mut().active = None;
                }
            } else {
                self.state_mut().last_title_press = Some((id, now, mouse));
                self.state_mut().window_drag_offset = Some(mouse - pos);
            }
        }
        if self.is_active(id) && down {
            if let Some(offset) = self.state().window_drag_offset {
                pos =
                    clamp_window_pos(mouse - offset, size, title_height, self.input().window_size);
            }
        }
        if released {
            self.state_mut().window_drag_offset = None;
        }

        // Simpan kembali state hasil interaksi frame ini.
        let visible_height = if collapsed { title_height } else { size.y };
        let rect = Rect::new(pos, Vec2::new(size.x, visible_height));
        {
            let state = self.state_mut().windows.entry(id).or_insert(WindowState {
                pos,
                size,
                scroll_y: 0.0,
                collapsed,
                content_height,
            });
            state.pos = pos;
            state.size = size;
            state.collapsed = collapsed;
            state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
        }

        // Scroll roda mouse: hanya window teratas di bawah mouse,
        // ter-clamp ke batas konten, tidak saat collapsed.
        let scroll_delta = self.input().scroll_delta.y;
        if !collapsed && scroll_delta != 0.0 && rect.contains(mouse) && self.mouse_reaches(Some(id))
        {
            self.set_scroll(
                id,
                self.scroll_of(id) + scroll_delta * SCROLL_PIXELS_PER_UNIT,
                max_scroll,
            );
        }
        let scroll_y = self.scroll_of(id).clamp(0.0, max_scroll);

        // Geometri scrollbar final untuk digambar di window_end,
        // mengikuti scroll dan ukuran setelah interaksi frame ini.
        let scrollbar = if !collapsed && max_scroll > 0.0 {
            Some(scrollbar_geom(
                rect,
                title_height,
                content_height,
                viewport_height,
                scroll_y,
            ))
        } else {
            None
        };

        // Catat rect final untuk gating oklusi dan wants_mouse_input.
        // Saat collapsed rect-nya hanya setinggi title bar, jadi area
        // di bawahnya bebas untuk window/widget lain frame berikutnya.
        self.register_window(id, rect);

        // Window menempati ruang di layout induk agar widget sesudahnya
        // diletakkan di bawahnya, walaupun posisi gambarnya absolut.
        let _ = self.allocate(rect.size);

        // --- Gambar latar + title bar + chevron ---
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
        // Chevron: menunjuk ke bawah saat terbuka, ke kanan saat
        // collapsed.
        let c = collapse_rect.center();
        let r = button_size * 0.28;
        let (a, b, d) = if collapsed {
            (
                Vec2::new(c.x - r * 0.6, c.y - r),
                Vec2::new(c.x + r, c.y),
                Vec2::new(c.x - r * 0.6, c.y + r),
            )
        } else {
            (
                Vec2::new(c.x - r, c.y - r * 0.6),
                Vec2::new(c.x, c.y + r),
                Vec2::new(c.x + r, c.y - r * 0.6),
            )
        };
        for (from, to) in [(a, b), (b, d)] {
            self.draw(DrawCommand::Line {
                from,
                to,
                color: colors.text,
                width: 1.8,
            });
        }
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
            Vec2::new(size.x, (visible_height - title_height).max(0.0)),
        );
        self.push_clip(content_rect);
        self.push_id(title);
        let content_cursor = Vec2::new(
            pos.x + padding.x,
            pos.y + title_height + padding.y - scroll_y,
        );
        // Lebar konten dikurangi scrollbar agar widget tidak berada
        // di bawahnya.
        let scrollbar_reserve = if scrollbar.is_some() {
            SCROLLBAR_WIDTH + 4.0
        } else {
            0.0
        };
        let content_width = (size.x - padding.x * 2.0 - scrollbar_reserve).max(0.0);
        self.push_layout_frame(LayoutFrame::new(
            Direction::Vertical,
            content_cursor,
            content_width,
        ));
        self.push_window_context(WindowFrame {
            id,
            rect,
            title_height,
            collapsed,
            suppressed: false,
            padding,
            scroll_y,
            scrollbar,
            scrollbar_hot,
            scrollbar_active,
        });
        true
    }

    fn scroll_of(&self, id: Id) -> f32 {
        self.state()
            .windows
            .get(&id)
            .map(|state| state.scroll_y)
            .unwrap_or(0.0)
    }

    fn set_scroll(&mut self, id: Id, value: f32, max_scroll: f32) {
        if let Some(state) = self.state_mut().windows.get_mut(&id) {
            state.scroll_y = if value.is_finite() {
                value.clamp(0.0, max_scroll)
            } else {
                0.0
            };
        }
    }

    /// Memperbarui drag resize satu zona: mencatat titik awal saat
    /// zona ditekan dan menerapkan delta mouse selama diseret.
    #[allow(clippy::too_many_arguments)]
    fn update_resize_drag(
        &mut self,
        zone_id: Id,
        resize_width: bool,
        resize_height: bool,
        mouse: Vec2,
        pressed: bool,
        down: bool,
        size: &mut Vec2,
    ) {
        if pressed && self.is_active(zone_id) {
            self.state_mut().window_resize_drag =
                Some((zone_id, mouse, *size, resize_width, resize_height));
        }
        if self.is_active(zone_id) && down {
            if let Some((drag_id, start_mouse, start_size, width_axis, height_axis)) =
                self.state().window_resize_drag
            {
                if drag_id == zone_id {
                    let delta = mouse - start_mouse;
                    if width_axis {
                        size.x = start_size.x + delta.x;
                    }
                    if height_axis {
                        size.y = start_size.y + delta.y;
                    }
                    *size = sanitize_window_size(*size);
                }
            }
        }
        if !down
            && matches!(self.state().window_resize_drag, Some((drag_id, ..)) if drag_id == zone_id)
        {
            self.state_mut().window_resize_drag = None;
        }
    }
}

/// Ukuran window yang sah: berhingga dan tidak di bawah minimum.
fn sanitize_window_size(size: Vec2) -> Vec2 {
    fn axis(value: f32, min: f32, fallback: f32) -> f32 {
        if value.is_finite() {
            value.max(min)
        } else {
            fallback
        }
    }
    Vec2::new(
        axis(size.x, MIN_WINDOW_SIZE.x, DEFAULT_SIZE.x),
        axis(size.y, MIN_WINDOW_SIZE.y, DEFAULT_SIZE.y),
    )
}

/// Meng-clamp posisi hasil seretan agar title bar selalu dapat
/// diraih: minimal 80 piksel lebar title dan seluruh tinggi title
/// bar tetap di dalam area gambar (S4).
fn clamp_window_pos(pos: Vec2, size: Vec2, title_height: f32, area: Vec2) -> Vec2 {
    if !area.x.is_finite() || !area.y.is_finite() || area.x <= 0.0 || area.y <= 0.0 {
        return pos;
    }
    let min_visible = 80.0_f32.min(size.x);
    Vec2::new(
        pos.x
            .clamp(-(size.x - min_visible), (area.x - min_visible).max(0.0)),
        pos.y.clamp(0.0, (area.y - title_height).max(0.0)),
    )
}
