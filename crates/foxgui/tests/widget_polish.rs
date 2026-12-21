//! Integration test Tahap 4: area label (S6), window collapse,
//! resize, scrollbar, kursor mouse, dan perbaikan murah S4/S5.

use foxgui::{DrawCommand, FoxGui, Input, MouseButton, MouseCursor, Rect, Vec2};

fn input_at(pos: Vec2) -> Input {
    Input::default().with_mouse_pos(pos)
}

fn press_at(pos: Vec2) -> Input {
    let mut input = input_at(pos);
    input.press_mouse(MouseButton::Left);
    input
}

fn release_at(pos: Vec2) -> Input {
    let mut input = input_at(pos);
    input.release_mouse(MouseButton::Left);
    input
}

fn drag_at(pos: Vec2) -> Input {
    let mut input = input_at(pos);
    input.mouse_down[0] = true;
    input
}

fn draw_texts(commands: &[DrawCommand]) -> Vec<&str> {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------
// S6: area interaksi label
// ---------------------------------------------------------------------

#[test]
fn checkbox_label_click_toggles_and_hovers() {
    let mut gui = FoxGui::new();
    let mut enabled = false;
    let run = |gui: &mut FoxGui, input: Input, enabled: &mut bool| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Uji").show(|gui| {
            response = Some(gui.checkbox("Aktifkan fitur", enabled));
        });
        gui.end_frame();
        response.expect("checkbox")
    };

    let rect = run(&mut gui, Input::default(), &mut enabled).rect();
    // Titik di atas teks label, jauh di kanan kotak centang.
    let label_point = Vec2::new(rect.max().x - 4.0, rect.center().y);
    let response = run(&mut gui, input_at(label_point), &mut enabled);
    assert!(response.hovered(), "hover menyala di atas label checkbox");
    run(&mut gui, press_at(label_point), &mut enabled);
    let response = run(&mut gui, release_at(label_point), &mut enabled);
    assert!(response.clicked() && response.changed());
    assert!(enabled, "klik label checkbox men-toggle nilai");
}

#[test]
fn text_input_label_click_focuses_without_touching_text_or_cursor() {
    let mut gui = FoxGui::new();
    let mut name = String::from("Halo");
    let run = |gui: &mut FoxGui, input: Input, name: &mut String| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Uji").show(|gui| {
            response = Some(gui.text_input("Nama pengguna", name));
        });
        let draw_data = gui.end_frame();
        (response.expect("field"), draw_data.mouse_cursor)
    };

    let (rect, _) = run(&mut gui, Input::default(), &mut name);
    let rect = rect.rect();
    let label_point = Vec2::new(rect.max().x - 4.0, rect.center().y);
    let (response, _) = run(&mut gui, input_at(label_point), &mut name);
    assert!(response.hovered(), "hover menyala di atas label text_input");

    run(&mut gui, press_at(label_point), &mut name);
    let (response, _) = run(&mut gui, release_at(label_point), &mut name);
    assert!(response.focused(), "klik label memberi fokus");
    assert_eq!(name, "Halo", "isi tidak berubah oleh klik label");

    // Kursor tetap di akhir (tidak dilompatkan klik label):
    // ketikan berikutnya menyisip di akhir.
    run(&mut gui, Input::default().with_text_input("X"), &mut name);
    assert_eq!(name, "HaloX");

    // Hover di atas field meminta kursor I-beam.
    let field_point = Vec2::new(rect.min.x + 20.0, rect.center().y);
    let (_, cursor) = run(&mut gui, input_at(field_point), &mut name);
    assert_eq!(cursor, MouseCursor::Text);
}

#[test]
fn slider_label_click_only_focuses_and_never_jumps_value() {
    let mut gui = FoxGui::new();
    let mut volume = 0.25_f32;
    let run = |gui: &mut FoxGui, input: Input, volume: &mut f32| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Uji").show(|gui| {
            response = Some(gui.slider("Volume suara", volume, 0.0..=1.0));
        });
        gui.end_frame();
        response.expect("slider")
    };

    let rect = run(&mut gui, Input::default(), &mut volume).rect();
    let label_point = Vec2::new(rect.max().x - 4.0, rect.center().y);
    let response = run(&mut gui, input_at(label_point), &mut volume);
    assert!(response.hovered(), "hover menyala di atas label slider");

    // Klik label: fokus, nilai tidak melompat ke maksimum (S6).
    run(&mut gui, press_at(label_point), &mut volume);
    assert_eq!(volume, 0.25, "tekan label tidak mengubah nilai");
    // Seret dari label masuk ke track sambil menahan: tetap tidak berubah.
    run(
        &mut gui,
        drag_at(Vec2::new(rect.min.x + 170.0, rect.center().y)),
        &mut volume,
    );
    assert_eq!(volume, 0.25, "drag dari label tidak mengubah nilai");
    let response = run(
        &mut gui,
        release_at(Vec2::new(rect.min.x + 170.0, rect.center().y)),
        &mut volume,
    );
    assert_eq!(volume, 0.25);
    assert!(response.focused(), "klik label memberi fokus keyboard");

    // Panah kanan saat fokus tetap bekerja setelah klik label.
    let mut right = Input::default();
    right.keys_pressed.push(foxgui::Key::Right);
    run(&mut gui, right, &mut volume);
    assert!(volume > 0.25, "panah menggeser nilai: {volume}");

    // Drag yang dimulai di track tetap mengubah nilai seperti biasa.
    let track_point = Vec2::new(rect.min.x + 90.0, rect.center().y);
    run(&mut gui, press_at(track_point), &mut volume);
    assert!((volume - 0.5).abs() < 0.05, "drag track: {volume}");
    run(&mut gui, release_at(track_point), &mut volume);
}

// ---------------------------------------------------------------------
// Window collapse
// ---------------------------------------------------------------------

/// Satu frame window "Panel" berisi tombol; mengembalikan
/// (respons tombol, teks yang digambar, begin mengembalikan true).
fn panel_frame(gui: &mut FoxGui, input: Input) -> (foxgui::Response, Vec<String>, bool) {
    gui.begin_frame(input);
    let mut response = None;
    let began = gui.window("Panel").begin();
    if began {
        response = Some(gui.button("Di dalam panel"));
        gui.window_end();
    }
    let draw_data = gui.end_frame();
    let texts = draw_texts(draw_data.commands())
        .into_iter()
        .map(str::to_string)
        .collect();
    (response.expect("tombol dibangun"), texts, began)
}

#[test]
fn collapse_chevron_hides_content_and_content_is_not_interactive() {
    let mut gui = FoxGui::new();
    let (button, texts, began) = panel_frame(&mut gui, Input::default());
    assert!(began);
    assert!(texts.iter().any(|t| t == "Di dalam panel"));
    let button_center = button.rect().center();
    // Chevron di kanan title bar window bawaan (20,20,340x260).
    let chevron = Vec2::new(345.0, 35.0);

    panel_frame(&mut gui, press_at(chevron));
    let (_, texts, began) = panel_frame(&mut gui, release_at(chevron));
    assert!(began, "begin tetap true saat collapsed");
    assert!(gui.is_window_collapsed("Panel"));
    assert!(
        !texts.iter().any(|t| t == "Di dalam panel"),
        "konten tidak digambar saat collapsed: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "Panel"),
        "title tetap digambar saat collapsed"
    );

    // Klik posisi lama tombol: tidak hover, tidak klik.
    let (button, _, _) = panel_frame(&mut gui, press_at(button_center));
    assert!(!button.hovered());
    let (button, _, _) = panel_frame(&mut gui, release_at(button_center));
    assert!(!button.clicked(), "konten collapsed tidak interaktif");

    // Klik chevron lagi membuka kembali; state persisten antar-frame.
    panel_frame(&mut gui, press_at(chevron));
    let (_, texts, _) = panel_frame(&mut gui, release_at(chevron));
    assert!(!gui.is_window_collapsed("Panel"));
    assert!(texts.iter().any(|t| t == "Di dalam panel"));
}

#[test]
fn collapse_double_click_title_bar_toggles() {
    let mut gui = FoxGui::new();
    panel_frame(&mut gui, Input::default());
    let title_point = Vec2::new(100.0, 35.0);

    // Klik pertama: belum collapse.
    panel_frame(&mut gui, press_at(title_point));
    panel_frame(&mut gui, release_at(title_point));
    assert!(!gui.is_window_collapsed("Panel"));

    // Tekanan kedua yang cepat di titik yang sama: collapse.
    panel_frame(&mut gui, press_at(title_point));
    assert!(
        gui.is_window_collapsed("Panel"),
        "klik ganda title bar men-collapse"
    );
    panel_frame(&mut gui, release_at(title_point));

    // Klik ganda lagi membuka.
    panel_frame(&mut gui, press_at(title_point));
    panel_frame(&mut gui, release_at(title_point));
    panel_frame(&mut gui, press_at(title_point));
    assert!(!gui.is_window_collapsed("Panel"));
    panel_frame(&mut gui, release_at(title_point));
}

#[test]
fn collapse_programmatic_api() {
    let mut gui = FoxGui::new();

    // default_collapsed: mulai collapsed, pengguna dapat membuka.
    gui.begin_frame(Input::default());
    gui.window("Awal").default_collapsed(true).show(|gui| {
        gui.label("Sembunyi");
    });
    let draw_data = gui.end_frame();
    assert!(gui.is_window_collapsed("Awal"));
    assert!(!draw_texts(draw_data.commands()).contains(&"Sembunyi"));

    // set_window_collapsed + is_window_collapsed di luar builder.
    gui.set_window_collapsed("Awal", false);
    assert!(!gui.is_window_collapsed("Awal"));
    gui.begin_frame(Input::default());
    gui.window("Awal").show(|gui| {
        gui.label("Sembunyi");
    });
    let draw_data = gui.end_frame();
    assert!(draw_texts(draw_data.commands()).contains(&"Sembunyi"));

    // collapsed(true) terkendali: ditegakkan setiap frame.
    gui.begin_frame(Input::default());
    gui.window("Awal").collapsed(true).show(|gui| {
        gui.label("Sembunyi");
    });
    gui.end_frame();
    assert!(gui.is_window_collapsed("Awal"));
}

#[test]
fn collapsed_window_does_not_block_widgets_below_it() {
    let mut gui = FoxGui::new();
    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        // Widget lepas di bawah area konten window collapsed.
        gui.set_cursor_pos(Vec2::new(40.0, 100.0));
        let loose = gui.button("Di bawah panel");
        gui.window("Panel").default_collapsed(true).show(|gui| {
            gui.label("Konten tersembunyi");
        });
        gui.end_frame();
        loose
    };
    let center = run(&mut gui, Input::default()).rect().center();
    // Frame kedua: rect collapsed (hanya title) menjadi dasar oklusi.
    run(&mut gui, Input::default());
    run(&mut gui, press_at(center));
    let loose = run(&mut gui, release_at(center));
    assert!(
        loose.clicked(),
        "area di bawah title window collapsed bebas diklik"
    );
}

// ---------------------------------------------------------------------
// Window resize
// ---------------------------------------------------------------------

/// Rect window terbesar yang digambar frame ini (latar window).
fn window_rect(commands: &[DrawCommand]) -> Rect {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, .. } => Some(*rect),
            _ => None,
        })
        .max_by(|a, b| {
            (a.width() * a.height())
                .partial_cmp(&(b.width() * b.height()))
                .expect("luas berhingga")
        })
        .expect("ada rect window")
}

fn resize_frame(gui: &mut FoxGui, input: Input) -> (Rect, MouseCursor) {
    gui.begin_frame(input);
    gui.window("Ubah").show(|gui| {
        gui.label("Isi");
    });
    let draw_data = gui.end_frame();
    (window_rect(draw_data.commands()), draw_data.mouse_cursor)
}

#[test]
fn resize_corner_drag_changes_size_persistently_and_sets_cursor() {
    let mut gui = FoxGui::new();
    let (rect, _) = resize_frame(&mut gui, Input::default());
    assert_eq!(rect.size, Vec2::new(340.0, 260.0));

    // Hover sudut kanan-bawah meminta kursor diagonal.
    let corner = Vec2::new(358.0, 274.0);
    let (_, cursor) = resize_frame(&mut gui, input_at(corner));
    assert_eq!(cursor, MouseCursor::ResizeDiagonal);
    // Hover tepi kanan meminta kursor horizontal.
    let (_, cursor) = resize_frame(&mut gui, input_at(Vec2::new(360.0, 150.0)));
    assert_eq!(cursor, MouseCursor::ResizeHorizontal);
    // Hover tepi bawah meminta kursor vertikal.
    let (_, cursor) = resize_frame(&mut gui, input_at(Vec2::new(150.0, 280.0)));
    assert_eq!(cursor, MouseCursor::ResizeVertical);

    // Seret sudut +60, +40.
    resize_frame(&mut gui, press_at(corner));
    let (rect, _) = resize_frame(&mut gui, drag_at(Vec2::new(418.0, 314.0)));
    assert_eq!(rect.size, Vec2::new(400.0, 300.0));
    resize_frame(&mut gui, release_at(Vec2::new(418.0, 314.0)));
    // Ukuran bertahan frame berikutnya tanpa interaksi.
    let (rect, _) = resize_frame(&mut gui, Input::default());
    assert_eq!(rect.size, Vec2::new(400.0, 300.0), "resize persisten");
}

#[test]
fn resize_right_edge_only_width_and_minimum_size() {
    let mut gui = FoxGui::new();
    resize_frame(&mut gui, Input::default());

    // Seret tepi kanan +50: hanya lebar berubah.
    resize_frame(&mut gui, press_at(Vec2::new(360.0, 150.0)));
    let (rect, _) = resize_frame(&mut gui, drag_at(Vec2::new(410.0, 220.0)));
    assert_eq!(rect.size, Vec2::new(390.0, 260.0));
    resize_frame(&mut gui, release_at(Vec2::new(410.0, 220.0)));

    // Seret sudut jauh ke kiri-atas: berhenti di ukuran minimum.
    let corner = Vec2::new(20.0 + 390.0 - 2.0, 274.0);
    resize_frame(&mut gui, press_at(corner));
    let (rect, _) = resize_frame(&mut gui, drag_at(Vec2::new(0.0, 0.0)));
    assert_eq!(rect.size, foxgui::MIN_WINDOW_SIZE);
    resize_frame(&mut gui, release_at(Vec2::new(0.0, 0.0)));
}

// ---------------------------------------------------------------------
// Scrollbar
// ---------------------------------------------------------------------

/// Frame window berisi `lines` label; mengembalikan
/// (y label pertama, rect scrollbar yang digambar).
fn scroll_frame(gui: &mut FoxGui, input: Input, lines: usize) -> (f32, Vec<Rect>) {
    gui.begin_frame(input);
    let mut first_y = None;
    gui.window("Gulir").show(|gui| {
        for i in 0..lines {
            let rect = gui.label(&format!("Baris {i}")).rect();
            if i == 0 {
                first_y = Some(rect.min.y);
            }
        }
    });
    let draw_data = gui.end_frame();
    // Track/thumb scrollbar: rect selebar 12 di tepi kanan window
    // (x = 20 + 340 - 14 = 346).
    let bars = draw_data
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, .. }
                if (rect.min.x - 346.0).abs() < 0.5 && (rect.width() - 12.0).abs() < 0.5 =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect();
    (first_y.expect("label pertama"), bars)
}

#[test]
fn scrollbar_appears_only_when_content_overflows() {
    let mut gui = FoxGui::new();
    let (_, bars) = scroll_frame(&mut gui, Input::default(), 3);
    assert!(bars.is_empty(), "konten muat: tanpa scrollbar {bars:?}");

    let mut gui = FoxGui::new();
    let (_, bars) = scroll_frame(&mut gui, Input::default(), 30);
    assert_eq!(bars.len(), 2, "track + thumb tampil: {bars:?}");
    let (track, thumb) = (bars[0], bars[1]);
    assert!(thumb.height() < track.height(), "thumb proporsional");
    assert!(thumb.height() >= 24.0, "thumb tidak terlalu kecil");
    assert_eq!(thumb.min.y, track.min.y, "scroll 0: thumb di atas");
}

#[test]
fn scrollbar_thumb_drag_scrolls_content() {
    let mut gui = FoxGui::new();
    let (before, bars) = scroll_frame(&mut gui, Input::default(), 30);
    let thumb = bars[1];
    let grab = thumb.center();
    scroll_frame(&mut gui, press_at(grab), 30);
    // Seret thumb ke bawah sejauh setengah lintasan track.
    let travel = bars[0].height() - thumb.height();
    let (after, _) = scroll_frame(
        &mut gui,
        drag_at(Vec2::new(grab.x, grab.y + travel * 0.5)),
        30,
    );
    scroll_frame(&mut gui, release_at(grab), 30);
    assert!(
        before - after > 150.0,
        "konten bergeser mengikuti thumb: {before} -> {after}"
    );
}

#[test]
fn scrollbar_track_click_pages_and_wheel_clamps_to_content() {
    let mut gui = FoxGui::new();
    let (before, bars) = scroll_frame(&mut gui, Input::default(), 30);
    let track = bars[0];
    // Klik track di bawah thumb: lompat satu halaman (viewport).
    // Di bawah thumb, tetapi di atas zona resize sudut di dasar track.
    let click = Vec2::new(track.center().x, track.min.y + 150.0);
    let (after_page, _) = scroll_frame(&mut gui, press_at(click), 30);
    scroll_frame(&mut gui, release_at(click), 30);
    assert!(
        before - after_page > 200.0,
        "klik track melompat halaman: {before} -> {after_page}"
    );

    // Roda mouse berlebihan ter-clamp ke batas bawah konten, dan
    // scroll lebih jauh tidak menggeser lagi.
    let wheel = input_at(Vec2::new(100.0, 100.0)).with_scroll_delta(Vec2::new(0.0, 100.0));
    let (at_bottom, _) = scroll_frame(&mut gui, wheel.clone(), 30);
    let (still_bottom, _) = scroll_frame(&mut gui, wheel, 30);
    assert_eq!(at_bottom, still_bottom, "scroll ter-clamp di batas konten");
    assert!(at_bottom < after_page, "roda mencapai batas bawah");

    // Roda ke atas berlebihan kembali tepat ke awal.
    let wheel_up = input_at(Vec2::new(100.0, 100.0)).with_scroll_delta(Vec2::new(0.0, -100.0));
    let (back_top, _) = scroll_frame(&mut gui, wheel_up, 30);
    assert_eq!(back_top, before, "scroll kembali ke 0, tidak negatif");
}

#[test]
fn scrollbar_wins_over_widget_underneath() {
    let mut gui = FoxGui::new();
    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Gulir").show(|gui| {
            // Tombol diletakkan manual menimpa area scrollbar.
            gui.set_cursor_pos(Vec2::new(320.0, 80.0));
            response = Some(gui.button("Di bawah scrollbar"));
            for i in 0..30 {
                gui.label(&format!("Baris {i}"));
            }
        });
        gui.end_frame();
        response.expect("tombol")
    };
    run(&mut gui, Input::default());
    // Tekan di atas thumb scrollbar (x 346..358, thumb mulai y 52).
    let point = Vec2::new(352.0, 80.0);
    let response = run(&mut gui, press_at(point));
    assert!(!response.hovered(), "scrollbar memenangkan hover");
    let response = run(&mut gui, release_at(point));
    assert!(!response.clicked(), "klik tidak tembus scrollbar");
}

#[test]
fn content_that_fits_cannot_scroll() {
    let mut gui = FoxGui::new();
    let (before, _) = scroll_frame(&mut gui, Input::default(), 3);
    let wheel = input_at(Vec2::new(100.0, 100.0)).with_scroll_delta(Vec2::new(0.0, 5.0));
    let (after, bars) = scroll_frame(&mut gui, wheel, 3);
    assert_eq!(before, after, "konten muat tidak bergeser");
    assert!(bars.is_empty());
}

// ---------------------------------------------------------------------
// Perbaikan murah S4/S5
// ---------------------------------------------------------------------

#[test]
fn sequential_windows_cascade_instead_of_stacking() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let mut first = None;
    let mut second = None;
    gui.window("Satu").show(|gui| {
        first = Some(gui.label("A").rect().min);
    });
    gui.window("Dua").show(|gui| {
        second = Some(gui.label("B").rect().min);
    });
    gui.end_frame();
    let (first, second) = (first.expect("satu"), second.expect("dua"));
    assert!(
        second.x > first.x && second.y > first.y,
        "window berurutan berjenjang: {first:?} -> {second:?}"
    );
}

#[test]
fn negative_style_is_sanitized_at_frame_start() {
    let mut gui = FoxGui::new();
    gui.style_mut().font_size = -5.0;
    gui.style_mut().item_spacing = Vec2::new(f32::NAN, -2.0);
    gui.begin_frame(Input::default());
    let rect = gui.label("Halo").rect();
    gui.end_frame();
    assert!(gui.style().font_size >= 1.0);
    assert!(rect.height() > 0.0 && rect.width() > 0.0);
}

#[test]
fn vertical_column_inside_horizontal_uses_content_width() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let mut rects = Vec::new();
    gui.window("Uji").show(|gui| {
        gui.horizontal(|gui| {
            gui.vertical(|gui| {
                rects.push(gui.button("A").rect());
                rects.push(gui.button("AB").rect());
            });
            rects.push(gui.button("Kanan").rect());
        });
    });
    gui.end_frame();
    let (a, _ab, right) = (rects[0], rects[1], rects[2]);
    assert!(
        right.min.x < a.min.x + 200.0,
        "kolom vertikal tidak mengonsumsi seluruh lebar: kanan di {}",
        right.min.x
    );
    assert!(right.min.x > a.max().x, "tetap di sebelah kanan kolom");
}

#[test]
fn empty_horizontal_adds_no_spacing() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let mut ys = Vec::new();
    gui.window("Uji").show(|gui| {
        ys.push(gui.label("Satu").rect());
        gui.horizontal(|_| {});
        ys.push(gui.label("Dua").rect());
    });
    gui.end_frame();
    let expected = ys[0].min.y + ys[0].height() + gui.style().item_spacing.y;
    assert_eq!(ys[1].min.y, expected, "horizontal kosong tanpa spacing");
}
