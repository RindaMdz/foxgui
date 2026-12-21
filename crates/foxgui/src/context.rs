//! [`FoxGui`]: konteks utama yang menjalankan lifecycle frame.
//!
//! Satu instance `FoxGui` memegang seluruh state GUI (style, input frame
//! aktif, ID stack, layout stack, state interaksi, dan draw list).
//! Tidak ada global state, sehingga beberapa instance dapat hidup
//! berdampingan, misalnya untuk test atau UI terpisah.

use crate::draw::{DrawCommand, DrawData, DrawList, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::id::{split_label, Id};
use crate::input::{Input, MouseButton};
use crate::layout::{Direction, LayoutFrame};
use crate::response::Response;
use crate::state::{scrollbar_geom, GuiState, WindowFrame};
use crate::style::Style;
use crate::text::{sanitize_font_size, sanitize_measured, ApproxTextMeasurer, TextMeasurer};

/// Konteks utama FoxGui.
///
/// Pola pemakaian setiap frame:
///
/// 1. [`FoxGui::begin_frame`] dengan [`Input`] dari backend.
/// 2. Panggil widget (`label`, `button`, `window`, ...). Widget langsung
///    mengembalikan [`Response`]; aplikasi bereaksi saat itu juga.
/// 3. [`FoxGui::end_frame`] menghasilkan [`DrawData`] untuk backend.
///
/// Urutan ini ditegakkan di semua build (keputusan D1 review
/// arsitektur): memanggil widget/layout di luar frame, `begin_frame`
/// ganda, atau `end_frame` tanpa `begin_frame` adalah panic dengan
/// pesan yang jelas, bukan diam-diam salah. Query murni
/// ([`FoxGui::style`], [`FoxGui::measure_text`],
/// [`FoxGui::wants_mouse_input`], dst.) tetap boleh dipanggil kapan pun.
pub struct FoxGui {
    style: Style,
    /// Measurer teks kustom dari backend; `None` = aproksimasi bawaan
    /// tanpa alokasi. Trait object dipilih agar tipe font backend tidak
    /// merembet menjadi parameter generik `FoxGui` yang harus dibawa
    /// semua pengguna; biayanya satu panggilan virtual per pengukuran.
    text_measurer: Option<Box<dyn TextMeasurer + Send>>,
    input: Input,
    draw_list: DrawList,
    state: GuiState,
    id_stack: Vec<Id>,
    layout_stack: Vec<LayoutFrame>,
    clip_stack: Vec<Rect>,
    /// Window yang sedang terbuka, terdalam di akhir. Frame-nya
    /// membawa geometri/status collapse untuk finalisasi window_end.
    window_stack: Vec<WindowFrame>,
    /// Bentuk kursor yang diminta widget frame ini.
    mouse_cursor: MouseCursor,
    /// Rect window frame terakhir yang selesai, urutan gambar
    /// (belakangan = di atas). Dipakai untuk gating oklusi: hit-test
    /// frame ini hanya boleh dimenangkan window teratas di bawah mouse
    /// menurut susunan frame sebelumnya (lihat `mouse_reaches`).
    prev_windows: Vec<(Id, Rect)>,
    /// Rect window yang sudah dimulai pada frame aktif, urutan gambar.
    current_windows: Vec<(Id, Rect)>,
    frame_active: bool,
    frame_count: u64,
    elapsed_time: f32,
}

impl Default for FoxGui {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FoxGui {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoxGui")
            .field("style", &self.style)
            .field("has_custom_text_measurer", &self.text_measurer.is_some())
            .field("input", &self.input)
            .field("frame_active", &self.frame_active)
            .field("frame_count", &self.frame_count)
            .field("elapsed_time", &self.elapsed_time)
            .finish_non_exhaustive()
    }
}

impl FoxGui {
    /// Membuat konteks baru dengan style bawaan.
    pub fn new() -> Self {
        Self::with_style(Style::default())
    }

    /// Membuat konteks baru dengan style tertentu.
    pub fn with_style(style: Style) -> Self {
        Self {
            style,
            text_measurer: None,
            input: Input::default(),
            draw_list: DrawList::new(),
            state: GuiState::default(),
            id_stack: Vec::new(),
            layout_stack: Vec::new(),
            clip_stack: Vec::new(),
            window_stack: Vec::new(),
            mouse_cursor: MouseCursor::Default,
            prev_windows: Vec::new(),
            current_windows: Vec::new(),
            frame_active: false,
            frame_count: 0,
            elapsed_time: 0.0,
        }
    }

    /// Style aktif.
    pub fn style(&self) -> &Style {
        &self.style
    }

    /// Style aktif yang dapat diubah; berlaku untuk widget berikutnya.
    pub fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Input frame aktif.
    pub fn input(&self) -> &Input {
        &self.input
    }

    /// Jumlah frame yang sudah dimulai sejak konteks dibuat.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Total waktu berjalan (jumlah `delta_time` semua frame), detik.
    pub fn elapsed_time(&self) -> f32 {
        self.elapsed_time
    }

    /// Apakah ada widget yang memegang fokus keyboard
    /// (backend dapat memakai ini untuk memutuskan meneruskan ketikan).
    ///
    /// Nilainya mencerminkan frame terakhir yang dibangun. Bila widget
    /// yang fokus hilang dari suatu frame, fokus dibersihkan di
    /// [`FoxGui::end_frame`] frame itu, jadi nilai ini tidak macet
    /// `true` selamanya.
    pub fn wants_keyboard_input(&self) -> bool {
        self.state.focused.is_some()
    }

    /// Apakah mouse sedang di atas / menekan GUI, sehingga backend
    /// tidak boleh meneruskan klik ke aplikasi di belakangnya.
    ///
    /// `true` bila mouse di atas widget interaktif, sedang menekan
    /// widget, atau berada di dalam badan window mana pun — termasuk
    /// area kosong window, bukan hanya title bar dan widgetnya.
    /// Posisi mouse dan rect window yang dipakai adalah dari frame
    /// terakhir yang dibangun (dan window yang sudah dimulai pada
    /// frame aktif), jadi backend sebaiknya membaca nilai ini setelah
    /// `end_frame` untuk memutuskan routing event berikutnya.
    pub fn wants_mouse_input(&self) -> bool {
        if self.state.hot.is_some() || self.state.active.is_some() {
            return true;
        }
        let mouse = self.input.mouse_pos;
        self.prev_windows
            .iter()
            .chain(self.current_windows.iter())
            .any(|(_, rect)| rect.contains(mouse))
    }

    /// Menghilangkan fokus keyboard saat ini.
    pub fn clear_focus(&mut self) {
        self.state.focused = None;
    }

    // -----------------------------------------------------------------
    // Lifecycle frame
    // -----------------------------------------------------------------

    /// Memulai frame baru dengan input dari backend.
    ///
    /// Setelah ini, panggil widget-widget, lalu akhiri dengan
    /// [`FoxGui::end_frame`].
    ///
    /// `input.pixels_per_point` disanitasi di sini (tidak
    /// berhingga/tidak positif menjadi `1.0`) dan diteruskan apa
    /// adanya ke [`DrawData::pixels_per_point`]; core tidak memakai
    /// faktor itu untuk geometri apa pun.
    ///
    /// # Panics
    ///
    /// Panic bila frame sebelumnya belum diakhiri dengan
    /// [`FoxGui::end_frame`].
    pub fn begin_frame(&mut self, mut input: Input) {
        assert!(
            !self.frame_active,
            "FoxGui: begin_frame dipanggil dua kali tanpa end_frame di antaranya"
        );
        input.pixels_per_point = input.effective_pixels_per_point();
        // Style dan daftar tombol disanitasi di batas frame agar
        // nilai tidak valid dari aplikasi/backend tidak merambat
        // menjadi geometri negatif atau edit teks ganda (S5/S10).
        self.style.sanitize();
        input.keys_pressed.dedup();
        self.mouse_cursor = MouseCursor::Default;
        self.elapsed_time += input.delta_time.max(0.0);
        self.frame_count += 1;
        self.input = input;
        self.draw_list.clear();
        self.state.hot = None;
        self.id_stack.clear();
        self.id_stack.push(Id::ROOT);
        self.layout_stack.clear();
        self.layout_stack.push(LayoutFrame::new(
            Direction::Vertical,
            Vec2::ZERO,
            self.input.window_size.x,
        ));
        self.clip_stack.clear();
        self.clip_stack
            .push(Rect::new(Vec2::ZERO, self.input.window_size));
        self.window_stack.clear();
        self.current_windows.clear();
        self.frame_active = true;
    }

    /// Mengakhiri frame dan mengembalikan data gambar untuk backend.
    ///
    /// Window yang lupa ditutup dengan `window_end` ditutup otomatis
    /// agar draw list tetap valid (tetap imbangi `begin()` dengan
    /// `window_end()`; penutupan otomatis adalah jaring pengaman,
    /// bukan pola yang didukung). Widget yang sedang aktif/fokus tetapi
    /// tidak digambar pada frame ini kehilangan state aktif/fokusnya di
    /// sini, sehingga UI kondisional tidak membuat interaksi macet.
    ///
    /// # Panics
    ///
    /// Panic bila tidak ada frame aktif (belum ada `begin_frame`, atau
    /// `end_frame` sudah dipanggil untuk frame ini).
    pub fn end_frame(&mut self) -> DrawData {
        assert!(
            self.frame_active,
            "FoxGui: end_frame dipanggil tanpa begin_frame yang aktif"
        );
        while !self.window_stack.is_empty() {
            self.close_window();
        }
        self.layout_stack.clear();
        self.id_stack.clear();
        self.clip_stack.clear();
        self.frame_active = false;
        // Susunan window frame ini menjadi dasar gating oklusi frame
        // berikutnya, dan state widget yang hilang dibersihkan.
        self.prev_windows = std::mem::take(&mut self.current_windows);
        self.state.end_frame_cleanup(self.frame_count);
        DrawData {
            draw_list: std::mem::take(&mut self.draw_list),
            window_size: self.input.window_size,
            pixels_per_point: self.input.effective_pixels_per_point(),
            mouse_cursor: self.mouse_cursor,
        }
    }

    // -----------------------------------------------------------------
    // ID stack
    // -----------------------------------------------------------------

    /// Id yang akan dimiliki widget berlabel `label` pada posisi stack
    /// saat ini. Memperhitungkan pemisah `##` (lihat modul [`crate::id`]).
    pub fn make_id(&self, label: &str) -> Id {
        let parent = self.id_stack.last().copied().unwrap_or(Id::ROOT);
        Id::derive(parent, split_label(label).1)
    }

    /// Mendorong scope identitas baru. Widget di dalamnya mendapat Id
    /// turunan dari `label`, sehingga label yang sama di scope berbeda
    /// tidak bertabrakan. Imbangi dengan [`FoxGui::pop_id`].
    pub fn push_id(&mut self, label: &str) {
        self.assert_frame_active("push_id");
        let id = self.make_id(label);
        self.id_stack.push(id);
    }

    /// Seperti [`FoxGui::push_id`], tetapi dengan indeks angka
    /// (mis. untuk item dalam list/loop).
    pub fn push_id_index(&mut self, index: usize) {
        self.assert_frame_active("push_id_index");
        let parent = self.id_stack.last().copied().unwrap_or(Id::ROOT);
        self.id_stack.push(Id::derive_index(parent, index));
    }

    /// Mengakhiri scope identitas terakhir.
    ///
    /// # Panics
    ///
    /// Panic di luar frame, atau bila tidak ada `push_id` yang belum
    /// diimbangi pada frame ini.
    pub fn pop_id(&mut self) {
        self.assert_frame_active("pop_id");
        assert!(
            self.id_stack.len() > 1,
            "FoxGui: pop_id tanpa push_id yang seimbang pada frame ini"
        );
        self.id_stack.pop();
    }

    /// Menjalankan closure di dalam scope identitas `label`
    /// (bentuk closure dari [`FoxGui::push_id`], tidak bisa lupa
    /// `pop_id`).
    pub fn with_id<R>(&mut self, label: &str, content: impl FnOnce(&mut Self) -> R) -> R {
        self.push_id(label);
        let result = content(self);
        self.pop_id();
        result
    }

    /// Seperti [`FoxGui::with_id`], dengan indeks angka.
    pub fn with_id_index<R>(&mut self, index: usize, content: impl FnOnce(&mut Self) -> R) -> R {
        self.push_id_index(index);
        let result = content(self);
        self.pop_id();
        result
    }

    // -----------------------------------------------------------------
    // Layout
    // -----------------------------------------------------------------

    /// Posisi kursor layout saat ini: tempat widget berikutnya diletakkan.
    pub fn cursor_pos(&self) -> Vec2 {
        self.layout_stack
            .last()
            .map(|frame| frame.cursor)
            .unwrap_or(Vec2::ZERO)
    }

    /// Memindahkan kursor layout secara manual.
    pub fn set_cursor_pos(&mut self, pos: Vec2) {
        self.ensure_layout();
        if let Some(frame) = self.layout_stack.last_mut() {
            frame.cursor = pos;
            // Sinkronkan titik awal agar remaining_width dan lebar
            // terpakai dihitung dari posisi manual ini (S5).
            frame.start_x = pos.x;
            frame.start_y = pos.y;
        }
    }

    /// Lebar yang masih tersedia pada baris/kolom saat ini.
    pub fn available_width(&self) -> f32 {
        self.layout_stack
            .last()
            .map(|frame| frame.remaining_width())
            .unwrap_or(0.0)
    }

    /// Menambah ruang kosong sebesar spacing bawaan.
    pub fn spacing(&mut self) {
        let amount = match self.current_direction() {
            Direction::Vertical => self.style.item_spacing.y,
            Direction::Horizontal => self.style.item_spacing.x,
        };
        self.add_space(amount);
    }

    /// Menambah ruang kosong sebesar `amount` piksel searah layout aktif.
    pub fn add_space(&mut self, amount: f32) {
        self.ensure_layout();
        let direction = self.current_direction();
        if let Some(frame) = self.layout_stack.last_mut() {
            match direction {
                Direction::Vertical => frame.cursor.y += amount,
                Direction::Horizontal => frame.cursor.x += amount,
            }
        }
    }

    /// Menata widget di dalam closure secara horizontal (berdampingan).
    ///
    /// ```no_run
    /// # use foxgui::{FoxGui, Input};
    /// # let mut gui = FoxGui::new();
    /// # gui.begin_frame(Input::default());
    /// gui.horizontal(|gui| {
    ///     gui.button("Kiri");
    ///     gui.button("Kanan");
    /// });
    /// # let _ = gui.end_frame();
    /// ```
    pub fn horizontal<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        self.begin_horizontal();
        let result = content(self);
        self.end_horizontal();
        result
    }

    /// Menata widget di dalam closure secara vertikal (bertumpuk).
    /// Ini arah bawaan; berguna untuk mengelompokkan di dalam baris horizontal.
    pub fn vertical<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        self.begin_vertical();
        let result = content(self);
        self.end_vertical();
        result
    }

    /// Memulai baris horizontal secara manual. Imbangi dengan
    /// [`FoxGui::end_horizontal`]. Bentuk closure [`FoxGui::horizontal`]
    /// lebih disarankan karena tidak bisa lupa ditutup.
    pub fn begin_horizontal(&mut self) {
        self.ensure_layout();
        let (cursor, available) = match self.layout_stack.last() {
            Some(frame) => (frame.cursor, frame.remaining_width()),
            None => (Vec2::ZERO, self.input.window_size.x),
        };
        self.layout_stack
            .push(LayoutFrame::new(Direction::Horizontal, cursor, available));
    }

    /// Mengakhiri baris horizontal dan menggeser kursor induk ke bawah.
    pub fn end_horizontal(&mut self) {
        let Some(frame) = self.pop_layout(Direction::Horizontal) else {
            return;
        };
        let used_width = (frame.cursor.x - frame.start_x - self.style.item_spacing.x).max(0.0);
        // Baris kosong tidak menambah spacing vertikal (S5).
        if used_width > 0.0 || frame.row_height > 0.0 {
            self.advance_parent(Vec2::new(used_width, frame.row_height));
        }
    }

    /// Memulai kolom vertikal secara manual. Imbangi dengan
    /// [`FoxGui::end_vertical`].
    pub fn begin_vertical(&mut self) {
        self.ensure_layout();
        let (cursor, available) = match self.layout_stack.last() {
            Some(frame) => (frame.cursor, frame.remaining_width()),
            None => (Vec2::ZERO, self.input.window_size.x),
        };
        self.layout_stack
            .push(LayoutFrame::new(Direction::Vertical, cursor, available));
    }

    /// Mengakhiri kolom vertikal dan menggeser kursor induk.
    pub fn end_vertical(&mut self) {
        let Some(frame) = self.pop_layout(Direction::Vertical) else {
            return;
        };
        let used_height = (frame.cursor.y - frame.start_y - self.style.item_spacing.y).max(0.0);
        // Kolom vertikal mengonsumsi lebar kontennya, bukan seluruh
        // lebar tersedia, saat berada di dalam baris horizontal (S5).
        if used_height > 0.0 || frame.max_content_width > 0.0 {
            self.advance_parent(Vec2::new(frame.max_content_width, used_height));
        }
    }

    // -----------------------------------------------------------------
    // Pengukuran teks
    // -----------------------------------------------------------------

    /// Memasang measurer teks dari backend font, menggantikan
    /// aproksimasi bawaan untuk seluruh widget mulai pengukuran
    /// berikutnya. Panggil sekali saat backend siap (boleh di luar
    /// frame); measurer hidup selama konteks ini.
    ///
    /// Measurer disimpan sebagai trait object agar tipe font backend
    /// tidak menjadi parameter generik `FoxGui`; closure
    /// `Fn(&str, f32) -> Vec2` juga diterima (lihat [`TextMeasurer`]).
    /// Syarat `Send` menjaga `FoxGui` tetap dapat dipindah antar-thread
    /// seperti sebelumnya.
    pub fn set_text_measurer(&mut self, measurer: impl TextMeasurer + Send + 'static) {
        self.text_measurer = Some(Box::new(measurer));
    }

    /// Seperti [`FoxGui::set_text_measurer`], untuk measurer yang
    /// sudah berbentuk trait object (mis. dipilih backend saat runtime).
    pub fn set_text_measurer_boxed(&mut self, measurer: Box<dyn TextMeasurer + Send>) {
        self.text_measurer = Some(measurer);
    }

    /// Melepas measurer kustom dan kembali ke aproksimasi bawaan
    /// ([`ApproxTextMeasurer`]).
    pub fn clear_text_measurer(&mut self) {
        self.text_measurer = None;
    }

    /// Apakah measurer teks kustom sedang terpasang.
    pub fn has_custom_text_measurer(&self) -> bool {
        self.text_measurer.is_some()
    }

    /// Mengukur teks pada ukuran font aktif (`style.font_size`).
    ///
    /// Memakai measurer kustom bila terpasang, selain itu aproksimasi
    /// bawaan `0.6 * font_size` per karakter (`0.35` untuk spasi)
    /// dengan tinggi `font_size` — deterministik dan cukup untuk
    /// layout MVP, tetapi tidak akurat untuk font nyata. Hasilnya
    /// advance width (`x`) dan tinggi kotak baris (`y`) dalam piksel
    /// logis, sudah disanitasi (tidak pernah NaN/negatif). Query murni:
    /// boleh dipanggil di luar frame.
    pub fn measure_text(&self, text: &str) -> Vec2 {
        self.measure_text_at(text, self.style.font_size)
    }

    /// Seperti [`FoxGui::measure_text`], pada `font_size` tertentu
    /// (piksel logis). `font_size` tidak berhingga/tidak positif
    /// diperlakukan sebagai `0.0`.
    pub fn measure_text_at(&self, text: &str, font_size: f32) -> Vec2 {
        let font_size = sanitize_font_size(font_size);
        let measured = match &self.text_measurer {
            Some(measurer) => measurer.measure(text, font_size),
            None => ApproxTextMeasurer.measure(text, font_size),
        };
        sanitize_measured(measured, font_size)
    }

    // -----------------------------------------------------------------
    // Internal: dipakai widget-widget di crate ini
    // -----------------------------------------------------------------

    pub(crate) fn current_direction(&self) -> Direction {
        self.layout_stack
            .last()
            .map(|frame| frame.direction)
            .unwrap_or(Direction::Vertical)
    }

    /// Penjaga lifecycle: operasi yang membangun UI hanya sah di dalam
    /// frame. Pelanggaran adalah bug pemrograman aplikasi, jadi panic
    /// dengan pesan jelas di semua build (keputusan D1 review
    /// arsitektur) — bukan diam-diam membuat stack dan membuang gambar.
    pub(crate) fn assert_frame_active(&self, action: &str) {
        assert!(
            self.frame_active,
            "FoxGui: {action} dipanggil di luar frame; \
             panggil begin_frame() dulu dan akhiri dengan end_frame()"
        );
    }

    /// Memastikan layout frame aktif tersedia. Stack layout/id/clip
    /// hanya dibuat oleh `begin_frame`; memanggil ini di luar frame
    /// panic lewat [`FoxGui::assert_frame_active`].
    pub(crate) fn ensure_layout(&mut self) {
        self.assert_frame_active("widget/layout");
        debug_assert!(
            !self.layout_stack.is_empty(),
            "layout stack kosong di dalam frame aktif"
        );
    }

    /// Apakah pembangunan UI saat ini berada di dalam window
    /// collapsed (atau window di dalam window collapsed). Konten
    /// yang ter-suppress tidak digambar, tidak interaktif, dan tidak
    /// menggeser layout; kode aplikasi di dalamnya tetap berjalan
    /// dan `begin()` tetap mengembalikan `true`.
    pub(crate) fn is_suppressed(&self) -> bool {
        self.window_stack
            .iter()
            .any(|frame| frame.collapsed || frame.suppressed)
    }

    /// Meminta bentuk kursor mouse untuk frame ini. Backend
    /// menerapkannya dari `DrawData::mouse_cursor`.
    pub(crate) fn request_cursor(&mut self, cursor: MouseCursor) {
        self.mouse_cursor = cursor;
    }

    /// Mengalokasikan area widget dari layout aktif.
    pub(crate) fn allocate(&mut self, size: Vec2) -> Rect {
        self.ensure_layout();
        if self.is_suppressed() {
            return Rect::new(self.cursor_pos(), Vec2::ZERO);
        }
        let spacing = self.style.item_spacing;
        match self.layout_stack.last_mut() {
            Some(frame) => frame.allocate(size, spacing),
            None => Rect::new(Vec2::ZERO, size),
        }
    }

    pub(crate) fn push_layout_frame(&mut self, frame: LayoutFrame) {
        self.layout_stack.push(frame);
    }

    pub(crate) fn pop_layout_frame(&mut self) -> Option<LayoutFrame> {
        self.layout_stack.pop()
    }

    fn pop_layout(&mut self, expected: Direction) -> Option<LayoutFrame> {
        self.assert_frame_active("end_horizontal/end_vertical");
        assert!(
            self.layout_stack.len() > 1,
            "FoxGui: end_horizontal/end_vertical tanpa begin yang seimbang pada frame ini"
        );
        let frame = self.layout_stack.pop()?;
        assert_eq!(
            frame.direction, expected,
            "FoxGui: arah layout tidak seimbang (begin dan end tidak berpasangan)"
        );
        Some(frame)
    }

    fn advance_parent(&mut self, content_size: Vec2) {
        let spacing = self.style.item_spacing;
        if let Some(parent) = self.layout_stack.last_mut() {
            match parent.direction {
                Direction::Vertical => {
                    parent.cursor.x = parent.start_x;
                    parent.cursor.y += content_size.y + spacing.y;
                }
                Direction::Horizontal => {
                    parent.cursor.x += content_size.x + spacing.x;
                    parent.row_height = parent.row_height.max(content_size.y);
                }
            }
        }
    }

    pub(crate) fn draw(&mut self, command: DrawCommand) {
        if self.is_suppressed() {
            return;
        }
        self.draw_list.push(command);
    }

    /// Menggambar tanpa supresi collapsed. Hanya untuk chrome window
    /// itu sendiri (scrollbar) saat window ditutup, ketika frame
    /// window-nya sudah dikeluarkan dari stack.
    pub(crate) fn draw_unsuppressed(&mut self, command: DrawCommand) {
        self.draw_list.push(command);
    }

    /// Mendorong clip baru. Clip efektif adalah *irisan* `rect` dengan
    /// clip aktif saat ini, dan rect efektif itulah yang diterbitkan
    /// sebagai [`DrawCommand::PushClip`], sehingga hit-test core dan
    /// gambar backend selalu sepakat tentang area yang terlihat.
    pub(crate) fn push_clip(&mut self, rect: Rect) {
        let effective = self.current_clip().intersection(rect);
        self.clip_stack.push(effective);
        self.draw(DrawCommand::PushClip { rect: effective });
    }

    pub(crate) fn pop_clip(&mut self) {
        // Hanya terbitkan PopClip bila benar-benar ada clip yang
        // ditutup, agar pasangan PushClip/PopClip selalu seimbang.
        if self.clip_stack.len() > 1 {
            self.clip_stack.pop();
            self.draw(DrawCommand::PopClip);
        }
    }

    /// Clip efektif saat ini: irisan seluruh clip yang sedang aktif
    /// (stack menyimpan hasil irisan di setiap tingkatnya).
    pub(crate) fn current_clip(&self) -> Rect {
        self.clip_stack
            .last()
            .copied()
            .unwrap_or_else(|| Rect::new(Vec2::ZERO, self.input.window_size))
    }

    pub(crate) fn push_window_context(&mut self, frame: WindowFrame) {
        self.window_stack.push(frame);
    }

    pub(crate) fn open_window_count(&self) -> usize {
        self.window_stack.len()
    }

    /// Jumlah window yang state-nya sudah dikenal. Dasar posisi
    /// cascade: window yang dibuka berurutan tidak lagi semuanya
    /// mulai di titik yang sama (S4).
    pub(crate) fn known_window_count(&self) -> usize {
        self.state.windows.len()
    }

    /// Menutup window terdalam: mengukur tinggi kontennya, meng-clamp
    /// scroll ke batas konten, menggambar scrollbar bila perlu, lalu
    /// mengeluarkan layout/clip/scope ID-nya. Dipakai `window_end`
    /// dan penutupan otomatis di `end_frame`.
    pub(crate) fn close_window(&mut self) {
        let Some(frame) = self.window_stack.pop() else {
            return;
        };
        let layout = self.pop_layout_frame();
        if !frame.collapsed && !frame.suppressed {
            if let Some(layout) = layout {
                // Tinggi konten termasuk padding atas+bawah. Kursor
                // layout sudah termasuk spacing ekor setelah widget
                // terakhir, jadi kurangi satu spacing vertikal.
                let spacing_y = self.style.item_spacing.y;
                let content_top = frame.rect.min.y + frame.title_height + frame.padding.y;
                let extent = (layout.cursor.y - spacing_y) - (content_top - frame.scroll_y);
                let content_height = (extent + frame.padding.y * 2.0).max(0.0);
                let viewport = (frame.rect.height() - frame.title_height).max(0.0);
                let max_scroll = (content_height - viewport).max(0.0);
                if let Some(state) = self.state.windows.get_mut(&frame.id) {
                    state.content_height = content_height;
                    state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
                }
            }
        }
        self.pop_clip();
        self.id_stack.pop();
        // Scrollbar digambar terakhir (di atas konten) dan di luar
        // clip konten, tetapi tetap di dalam clip window induk.
        // Bila frame ini yang pertama mengukur konten panjang,
        // geometrinya dihitung dari tinggi konten yang baru terukur
        // agar scrollbar langsung tampil frame ini juga.
        if !frame.collapsed && !frame.suppressed {
            let scrollbar = frame.scrollbar.or_else(|| {
                let state = self.state.windows.get(&frame.id)?;
                let viewport = (frame.rect.height() - frame.title_height).max(0.0);
                (state.content_height > viewport).then(|| {
                    scrollbar_geom(
                        frame.rect,
                        frame.title_height,
                        state.content_height,
                        viewport,
                        state.scroll_y,
                    )
                })
            });
            if let Some(scrollbar) = scrollbar {
                let colors = self.style.colors;
                self.draw_unsuppressed(DrawCommand::Rect {
                    rect: scrollbar.track,
                    color: colors.frame_bg,
                    rounding: self.style.rounding,
                    border_width: 0.0,
                    border_color: crate::style::Color::TRANSPARENT,
                });
                self.draw_unsuppressed(DrawCommand::Rect {
                    rect: scrollbar.thumb,
                    color: if frame.scrollbar_active {
                        colors.accent
                    } else if frame.scrollbar_hot {
                        colors.button_hovered
                    } else {
                        colors.button
                    },
                    rounding: self.style.rounding,
                    border_width: 0.0,
                    border_color: crate::style::Color::TRANSPARENT,
                });
            }
        }
    }

    /// Mencatat rect window yang baru dimulai pada frame aktif, dalam
    /// urutan gambar. Susunan ini menjadi `prev_windows` di akhir frame.
    pub(crate) fn register_window(&mut self, id: Id, rect: Rect) {
        self.current_windows.retain(|(existing, _)| *existing != id);
        self.current_windows.push((id, rect));
    }

    /// Apakah mouse saat ini dapat "mencapai" widget milik window
    /// `owner` (`None` = widget lepas di luar window mana pun), atau
    /// terhalang window lain yang menutupinya.
    ///
    /// Model oklusi FoxGui (keputusan D3 review arsitektur): gating
    /// berbasis susunan window *frame sebelumnya*, karena dalam
    /// immediate-mode urutan gambar frame ini belum diketahui saat
    /// widget pertama diproses, sedangkan `Response` dibutuhkan
    /// aplikasi saat itu juga. Aturannya:
    ///
    /// - Bila tidak ada window frame sebelumnya di bawah mouse, semua
    ///   widget dapat dicapai.
    /// - Widget di dalam window hanya dapat dicapai bila window-nya
    ///   adalah window teratas di bawah mouse, atau window-nya baru
    ///   muncul frame ini (belum ada di susunan sebelumnya).
    /// - Widget lepas hanya dapat dicapai bila window teratas di bawah
    ///   mouse sudah dimulai (dan ditutup) lebih dulu pada frame ini,
    ///   artinya widget itu digambar *di atas* window tersebut.
    ///   Widget lepas yang digambar sebelum window berada di bawahnya
    ///   dan terhalang.
    ///
    /// Konsekuensinya ada jeda satu frame untuk window yang baru muncul
    /// atau baru berpindah menutupi widget lain; mulai frame berikutnya
    /// gating-nya tepat. Di antara widget lepas yang saling tumpang
    /// tindih tanpa window, yang pertama diproses memenangkan interaksi
    /// (first-wins).
    pub(crate) fn mouse_reaches(&self, owner: Option<Id>) -> bool {
        let mouse = self.input.mouse_pos;
        let Some(top) = self
            .prev_windows
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(mouse))
            .map(|(id, _)| *id)
        else {
            return true;
        };
        match owner {
            Some(owner_id) => {
                owner_id == top || !self.prev_windows.iter().any(|(id, _)| *id == owner_id)
            }
            None => self.current_windows.iter().any(|(id, _)| *id == top),
        }
    }

    /// Seperti [`FoxGui::mouse_reaches`], dengan pemilik widget diambil
    /// dari window terdalam yang sedang terbuka.
    pub(crate) fn mouse_reaches_current(&self) -> bool {
        self.mouse_reaches(self.window_stack.last().map(|frame| frame.id))
    }

    pub(crate) fn state(&self) -> &GuiState {
        &self.state
    }

    pub(crate) fn state_mut(&mut self) -> &mut GuiState {
        &mut self.state
    }

    pub(crate) fn is_active(&self, id: Id) -> bool {
        self.state.active == Some(id)
    }

    pub(crate) fn is_focused(&self, id: Id) -> bool {
        self.state.focused == Some(id)
    }

    /// Logika interaksi bersama semua widget yang dapat diklik:
    /// hover, tekan (menjadi aktif + fokus), dan klik
    /// (ditekan lalu dilepas di atas widget yang sama).
    pub(crate) fn interact(&mut self, id: Id, rect: Rect) -> Response {
        self.interact_in_window(id, rect, self.window_stack.last().map(|frame| frame.id))
    }

    /// Seperti [`FoxGui::interact`], tetapi pemilik window dinyatakan
    /// eksplisit. Dipakai title bar window, yang berinteraksi sebelum
    /// window-nya masuk window stack.
    pub(crate) fn interact_in_window(&mut self, id: Id, rect: Rect, owner: Option<Id>) -> Response {
        if self.is_suppressed() {
            // Di dalam window collapsed: tidak hover, tidak klik,
            // tidak fokus, dan tidak dicatat terlihat — sehingga
            // active/focus lama dibersihkan di akhir frame (K1).
            return Response::new(id, rect);
        }
        self.state.mark_seen(id, self.frame_count);
        let mouse = self.input.mouse_pos;
        let inside = rect.contains(mouse) && self.current_clip().contains(mouse);
        // Widget yang sedang aktif (diseret) selalu dapat dicapai mouse,
        // termasuk saat mouse bergerak di atas window lain: drag capture.
        let reachable = self.state.active == Some(id) || self.mouse_reaches(owner);
        // First-wins: widget yang lebih dulu diproses frame ini dan
        // sudah memenangkan hover (mis. scrollbar/resize/collapse
        // window, yang diinteraksikan sebelum konten) tidak dapat
        // direbut widget berikutnya yang tumpang tindih.
        let hot_taken = matches!(self.state.hot, Some(hot) if hot != id);
        let hovered = inside
            && reachable
            && !hot_taken
            && (self.state.active.is_none() || self.state.active == Some(id));
        if hovered {
            self.state.hot = Some(id);
        }

        let mut response = Response::new(id, rect);
        response.set_hovered(hovered);

        if hovered && self.input.is_mouse_pressed(MouseButton::Left) && self.state.active.is_none()
        {
            self.state.active = Some(id);
            self.state.focused = Some(id);
        }

        if self.state.active == Some(id) {
            if self.input.is_mouse_released(MouseButton::Left) {
                response.set_clicked(inside);
                self.state.active = None;
            } else if !self.input.is_mouse_down(MouseButton::Left) {
                // Tombol sudah tidak ditahan tetapi event lepas terlewat
                // (mis. fokus window hilang): bersihkan state aktif.
                self.state.active = None;
            }
        }

        response.set_focused(self.state.focused == Some(id));
        response
    }
}
