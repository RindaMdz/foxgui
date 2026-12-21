//! Test regresi untuk empat temuan kritis review arsitektur/API
//! (`docs/review-arsitektur-api.md`): K1 state macet, K2 oklusi,
//! K3 clip intersect, K4 slider tidak valid.

// Range terbalik di file ini disengaja: itulah yang sedang diuji (K4).
#![allow(clippy::reversed_empty_ranges)]

use foxgui::{DrawCommand, FoxGui, Input, MouseButton, Rect, Vec2};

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

// ---------------------------------------------------------------------
// K1: active/focus tidak macet bila widget hilang; state di-GC
// ---------------------------------------------------------------------

#[test]
fn k1_active_cleared_when_widget_disappears() {
    let mut gui = FoxGui::new();

    // Frame dengan tombol A atau B di posisi yang sama (UI kondisional).
    let run = |gui: &mut FoxGui, input: Input, show_a: bool| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Uji").show(|gui| {
            response = Some(if show_a {
                gui.button("Tombol A")
            } else {
                gui.button("Tombol B")
            });
        });
        gui.end_frame();
        response.expect("tombol dibangun")
    };

    let center = run(&mut gui, Input::default(), true).rect().center();

    // Tekan A, lalu A hilang dari frame berikutnya (panel menutup diri).
    run(&mut gui, press_at(center), true);
    let mut held = input_at(center);
    held.mouse_down[0] = true;
    run(&mut gui, held, false);
    run(&mut gui, release_at(center), false);

    // B harus bisa diklik normal setelah itu.
    run(&mut gui, press_at(center), false);
    let response = run(&mut gui, release_at(center), false);
    assert!(
        response.clicked(),
        "tombol B harus bisa diklik setelah A hilang"
    );
}

#[test]
fn k1_focus_cleared_when_text_field_disappears() {
    let mut gui = FoxGui::new();
    let mut text = String::new();

    let run = |gui: &mut FoxGui, input: Input, show: bool, text: &mut String| {
        gui.begin_frame(input);
        let mut rect = None;
        gui.window("Uji").show(|gui| {
            if show {
                rect = Some(gui.text_input("Nama", text).rect());
            } else {
                gui.label("Field disembunyikan");
            }
        });
        gui.end_frame();
        rect
    };

    let rect = run(&mut gui, Input::default(), true, &mut text).expect("rect field");
    let click = Vec2::new(rect.min.x + 20.0, rect.center().y);
    run(&mut gui, press_at(click), true, &mut text);
    run(&mut gui, release_at(click), true, &mut text);
    assert!(gui.wants_keyboard_input(), "field fokus setelah diklik");

    // Field hilang: fokus harus dilepas, bukan macet selamanya.
    run(&mut gui, Input::default(), false, &mut text);
    assert!(
        !gui.wants_keyboard_input(),
        "fokus harus bersih setelah field hilang satu frame"
    );
}

#[test]
fn k1_window_state_survives_brief_hide_but_is_eventually_collected() {
    let mut gui = FoxGui::new();

    let label_pos = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut rect = None;
        gui.window("Geser").show(|gui| {
            rect = Some(gui.label("Konten").rect());
        });
        gui.end_frame();
        rect.expect("rect label").min
    };

    let before = label_pos(&mut gui, Input::default());
    // Seret window +50, +30.
    let grab = Vec2::new(before.x + 10.0, 35.0);
    label_pos(&mut gui, press_at(grab));
    let drag_pos = Vec2::new(grab.x + 50.0, grab.y + 30.0);
    let mut drag = input_at(drag_pos);
    drag.mouse_down[0] = true;
    label_pos(&mut gui, drag);
    label_pos(&mut gui, release_at(drag_pos));
    let moved = label_pos(&mut gui, Input::default());
    assert_eq!(moved, Vec2::new(before.x + 50.0, before.y + 30.0));

    // Disembunyikan sebentar: posisi hasil seretan tetap diingat.
    for _ in 0..10 {
        gui.begin_frame(Input::default());
        gui.end_frame();
    }
    assert_eq!(label_pos(&mut gui, Input::default()), moved);

    // Disembunyikan sangat lama: state dibersihkan (GC), window kembali
    // ke posisi awal berjenjang, bukan membocorkan memori selamanya.
    for _ in 0..3700 {
        gui.begin_frame(Input::default());
        gui.end_frame();
    }
    assert_eq!(label_pos(&mut gui, Input::default()), before);
}

// ---------------------------------------------------------------------
// K2: oklusi / z-order
// ---------------------------------------------------------------------

#[test]
fn k2_topmost_window_widget_wins_click() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut bawah = None;
        let mut atas = None;
        gui.window("Bawah")
            .position(Vec2::new(20.0, 20.0))
            .size(Vec2::new(340.0, 260.0))
            .show(|gui| {
                bawah = Some(gui.button("Target##bawah"));
            });
        gui.window("Atas")
            .position(Vec2::new(20.0, 20.0))
            .size(Vec2::new(340.0, 260.0))
            .show(|gui| {
                atas = Some(gui.button("Target##atas"));
            });
        gui.end_frame();
        (bawah.expect("bawah"), atas.expect("atas"))
    };

    // Frame pertama menetapkan rect window untuk gating frame berikutnya.
    let (bawah, atas) = run(&mut gui, Input::default());
    assert_eq!(bawah.rect(), atas.rect(), "tombol bertumpuk persis");
    let center = atas.rect().center();

    let (bawah, atas) = run(&mut gui, press_at(center));
    assert!(!bawah.hovered(), "widget bawah tidak boleh hover");
    assert!(atas.hovered(), "widget atas yang hover");

    let (bawah, atas) = run(&mut gui, release_at(center));
    assert!(!bawah.clicked(), "widget bawah tidak boleh menerima klik");
    assert!(atas.clicked(), "widget teratas memenangkan klik");
}

#[test]
fn k2_only_topmost_overlapping_window_scrolls() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut bawah_y = None;
        let mut atas_y = None;
        gui.window("Bawah")
            .position(Vec2::new(20.0, 20.0))
            .size(Vec2::new(340.0, 260.0))
            .show(|gui| {
                bawah_y = Some(gui.label("Konten bawah").rect().min.y);
                for i in 0..30 {
                    gui.label(&format!("Baris bawah {i}"));
                }
            });
        gui.window("Atas")
            .position(Vec2::new(20.0, 20.0))
            .size(Vec2::new(340.0, 260.0))
            .show(|gui| {
                atas_y = Some(gui.label("Konten atas").rect().min.y);
                for i in 0..30 {
                    gui.label(&format!("Baris atas {i}"));
                }
            });
        gui.end_frame();
        (bawah_y.expect("bawah"), atas_y.expect("atas"))
    };

    let (bawah_before, atas_before) = run(&mut gui, Input::default());
    let scroll = input_at(Vec2::new(100.0, 100.0)).with_scroll_delta(Vec2::new(0.0, 1.0));
    let (bawah_after, atas_after) = run(&mut gui, scroll);

    assert_eq!(bawah_after, bawah_before, "window bawah tidak ikut scroll");
    assert!(atas_after < atas_before, "window atas menerima scroll");
}

#[test]
fn k2_wants_mouse_input_over_window_body() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        gui.window("Uji").show(|gui| {
            gui.label("Halo");
        });
        let during = gui.wants_mouse_input();
        gui.end_frame();
        (during, gui.wants_mouse_input())
    };

    run(&mut gui, Input::default());
    // Mouse di badan window (jauh dari title bar dan label):
    // klik tidak boleh tembus ke aplikasi.
    let (during, after) = run(&mut gui, input_at(Vec2::new(300.0, 250.0)));
    assert!(during, "mouse di badan window milik GUI");
    assert!(after, "setelah end_frame pun tetap milik GUI");

    // Mouse jauh di luar window: bukan milik GUI.
    let (_, after) = run(&mut gui, input_at(Vec2::new(700.0, 500.0)));
    assert!(!after, "mouse di luar window bukan milik GUI");
}

#[test]
fn k2_loose_widget_under_window_is_blocked() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        // Widget lepas digambar SEBELUM window, jadi berada di bawahnya.
        gui.set_cursor_pos(Vec2::new(40.0, 80.0));
        let loose = gui.button("Di bawah");
        gui.window("Atas").show(|gui| {
            gui.label("Menutupi");
        });
        gui.end_frame();
        loose
    };

    let center = run(&mut gui, Input::default()).rect().center();
    run(&mut gui, press_at(center));
    let loose = run(&mut gui, release_at(center));
    assert!(!loose.clicked(), "klik tidak tembus window ke widget bawah");
}

// ---------------------------------------------------------------------
// K3: clip di-intersect
// ---------------------------------------------------------------------

#[test]
fn k3_nested_clip_intersects_for_hit_test_and_draw() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut response = None;
        gui.window("Luar")
            .position(Vec2::new(0.0, 0.0))
            .size(Vec2::new(200.0, 200.0))
            .show(|gui| {
                gui.window("Dalam")
                    .position(Vec2::new(150.0, 50.0))
                    .size(Vec2::new(200.0, 200.0))
                    .show(|gui| {
                        response = Some(gui.button("Menjorok"));
                    });
            });
        let draw_data = gui.end_frame();
        (response.expect("tombol dalam"), draw_data)
    };

    let (response, draw_data) = run(&mut gui, Input::default());
    // Tombol menjorok keluar dari clip window luar (x > 200).
    assert!(
        response.rect().max().x > 200.0,
        "rect tombol: {:?}",
        response.rect()
    );

    // PushClip yang diterbitkan adalah clip EFEKTIF hasil intersect:
    // konten dalam (150,80,200x170) ∩ konten luar (0,30,200x170).
    let clips: Vec<Rect> = draw_data
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::PushClip { rect } => Some(*rect),
            _ => None,
        })
        .collect();
    assert!(
        clips.contains(&Rect::from_xywh(150.0, 80.0, 50.0, 120.0)),
        "clip efektif hasil intersect harus diterbitkan, dapat: {clips:?}"
    );
    let summary = draw_data.draw_list.summary();
    assert_eq!(summary.push_clips, summary.pop_clips, "clip seimbang");

    // Klik pada bagian tombol yang ter-clip: tidak hover, tidak klik.
    let clipped_point = Vec2::new(210.0, response.rect().center().y);
    let (response, _) = run(&mut gui, press_at(clipped_point));
    assert!(!response.hovered(), "bagian ter-clip tidak boleh hover");
    let (response, _) = run(&mut gui, release_at(clipped_point));
    assert!(!response.clicked(), "bagian ter-clip tidak boleh diklik");
}

// ---------------------------------------------------------------------
// K4: slider tidak panic / tidak NaN / slider_int presisi
// ---------------------------------------------------------------------

fn assert_draw_finite(gui: &mut FoxGui) {
    let draw_data = gui.end_frame();
    for command in draw_data.commands() {
        let finite = match command {
            DrawCommand::Rect {
                rect,
                rounding,
                border_width,
                ..
            } => {
                rect.min.x.is_finite()
                    && rect.min.y.is_finite()
                    && rect.size.x.is_finite()
                    && rect.size.y.is_finite()
                    && rounding.is_finite()
                    && border_width.is_finite()
            }
            DrawCommand::Circle { center, radius, .. } => {
                center.x.is_finite() && center.y.is_finite() && radius.is_finite()
            }
            DrawCommand::Line {
                from, to, width, ..
            } => {
                from.x.is_finite()
                    && from.y.is_finite()
                    && to.x.is_finite()
                    && to.y.is_finite()
                    && width.is_finite()
            }
            DrawCommand::Text { pos, font_size, .. } => {
                pos.x.is_finite() && pos.y.is_finite() && font_size.is_finite()
            }
            DrawCommand::PushClip { rect } => {
                rect.min.x.is_finite()
                    && rect.min.y.is_finite()
                    && rect.size.x.is_finite()
                    && rect.size.y.is_finite()
            }
            DrawCommand::PopClip => true,
            // DrawCommand #[non_exhaustive]: backend wajib wildcard dan
            // mengabaikan perintah yang belum dikenalnya.
            _ => true,
        };
        assert!(finite, "draw command tidak boleh NaN/inf: {command:?}");
    }
}

fn slider_frame(gui: &mut FoxGui, value: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    gui.begin_frame(Input::default());
    let mut changed = false;
    gui.window("Uji").show(|gui| {
        changed = gui.slider("Nilai", value, range).changed();
    });
    assert_draw_finite(gui);
    changed
}

#[test]
fn k4_slider_reversed_range_does_not_panic() {
    let mut gui = FoxGui::new();
    let mut value = 0.5_f32;
    slider_frame(&mut gui, &mut value, 1.0..=0.0);
    assert_eq!(value, 0.5, "range terbalik ditukar, nilai di dalam tetap");

    let mut value = 20.0_f32;
    slider_frame(&mut gui, &mut value, 10.0..=0.0);
    assert_eq!(value, 10.0, "nilai di-clamp ke batas atas hasil tukar");
}

#[test]
fn k4_slider_nan_and_infinite_inputs_are_sanitized() {
    let mut gui = FoxGui::new();

    // Nilai NaN diganti min.
    let mut value = f32::NAN;
    slider_frame(&mut gui, &mut value, 2.0..=5.0);
    assert_eq!(value, 2.0);

    // Nilai tak hingga di-clamp.
    let mut value = f32::INFINITY;
    slider_frame(&mut gui, &mut value, 0.0..=1.0);
    assert_eq!(value, 1.0);
    let mut value = f32::NEG_INFINITY;
    slider_frame(&mut gui, &mut value, 0.0..=1.0);
    assert_eq!(value, 0.0);

    // Batas NaN diganti batas lainnya; keduanya NaN menjadi 0..=0.
    let mut value = 0.5_f32;
    slider_frame(&mut gui, &mut value, f32::NAN..=1.0);
    assert_eq!(value, 1.0);
    let mut value = 0.5_f32;
    slider_frame(&mut gui, &mut value, 0.0..=f32::NAN);
    assert_eq!(value, 0.0);
    let mut value = 5.0_f32;
    slider_frame(&mut gui, &mut value, f32::NAN..=f32::NAN);
    assert_eq!(value, 0.0);

    // Batas tak hingga tidak menghasilkan draw NaN/inf.
    let mut value = 5.0_f32;
    slider_frame(&mut gui, &mut value, 0.0..=f32::INFINITY);
    assert_eq!(value, 5.0);
    let mut value = 0.0_f32;
    slider_frame(&mut gui, &mut value, f32::NEG_INFINITY..=f32::INFINITY);
    assert_eq!(value, 0.0);
}

#[test]
fn k4_slider_int_large_value_unchanged_without_interaction() {
    let mut gui = FoxGui::new();

    // 2^24 + 1 tidak terwakili persis di f32; tanpa interaksi nilai
    // tidak boleh berubah diam-diam.
    let mut value = 16_777_217_i32;
    gui.begin_frame(Input::default());
    let mut changed = true;
    gui.window("Uji").show(|gui| {
        changed = gui
            .slider_int("Besar", &mut value, 0..=100_000_000)
            .changed();
    });
    gui.end_frame();
    assert_eq!(value, 16_777_217);
    assert!(!changed, "tanpa interaksi tidak boleh changed");

    let mut value = -16_777_217_i32;
    gui.begin_frame(Input::default());
    let mut changed = true;
    gui.window("Uji").show(|gui| {
        changed = gui
            .slider_int("Besar negatif", &mut value, -100_000_000..=0)
            .changed();
    });
    gui.end_frame();
    assert_eq!(value, -16_777_217);
    assert!(!changed);

    // Range int terbalik juga tidak panic.
    let mut value = 20_i32;
    gui.begin_frame(Input::default());
    gui.window("Uji").show(|gui| {
        gui.slider_int("Terbalik", &mut value, 10..=0);
    });
    gui.end_frame();
    assert_eq!(value, 10);
}
