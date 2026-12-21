//! Integration test interaksi: mensimulasikan frame-frame input
//! seperti yang dilakukan backend platform, lalu memeriksa reaksi widget.

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Vec2};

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

/// Menjalankan satu frame yang hanya berisi tombol "Klik".
/// Mengembalikan (rect tombol, apakah diklik frame ini).
fn button_frame(gui: &mut FoxGui, input: Input) -> (Rect, bool) {
    gui.begin_frame(input);
    let mut result = None;
    gui.window("Uji").show(|gui| {
        let response = gui.button("Klik");
        result = Some((response.rect(), response.clicked()));
    });
    let draw_data = gui.end_frame();
    assert!(!draw_data.is_empty());
    result.expect("tombol harus dibangun")
}

#[test]
fn button_click_requires_press_and_release_inside() {
    let mut gui = FoxGui::new();

    // Frame awal: cari posisi tombol.
    let (rect, clicked) = button_frame(&mut gui, Input::default());
    assert!(!clicked);
    let center = rect.center();

    // Tekan saja belum klik.
    let (_, clicked) = button_frame(&mut gui, press_at(center));
    assert!(!clicked);

    // Lepas di dalam: klik.
    let (_, clicked) = button_frame(&mut gui, release_at(center));
    assert!(clicked);

    // Tekan di dalam, lepas di luar: bukan klik.
    button_frame(&mut gui, press_at(center));
    let (_, clicked) = button_frame(&mut gui, release_at(Vec2::new(700.0, 500.0)));
    assert!(!clicked);
}

#[test]
fn checkbox_toggles_on_click() {
    let mut gui = FoxGui::new();
    let mut enabled = false;

    let run = |gui: &mut FoxGui, input: Input, enabled: &mut bool| {
        gui.begin_frame(input);
        let mut rect = None;
        let mut changed = false;
        gui.window("Uji").show(|gui| {
            let response = gui.checkbox("Aktif", enabled);
            rect = Some(response.rect());
            changed = response.changed();
        });
        gui.end_frame();
        (rect.expect("rect checkbox"), changed)
    };

    let (rect, _) = run(&mut gui, Input::default(), &mut enabled);
    let center = rect.center();
    run(&mut gui, press_at(center), &mut enabled);
    assert!(!enabled, "belum berubah saat baru ditekan");
    let (_, changed) = run(&mut gui, release_at(center), &mut enabled);
    assert!(changed);
    assert!(enabled);

    run(&mut gui, press_at(center), &mut enabled);
    let (_, changed) = run(&mut gui, release_at(center), &mut enabled);
    assert!(changed);
    assert!(!enabled);
}

#[test]
fn slider_drag_changes_value_and_clamps() {
    let mut gui = FoxGui::new();
    let mut volume = 0.0_f32;

    let run = |gui: &mut FoxGui, input: Input, volume: &mut f32| {
        gui.begin_frame(input);
        let mut rect = None;
        let mut changed = false;
        gui.window("Uji").show(|gui| {
            let response = gui.slider("Volume", volume, 0.0..=10.0);
            rect = Some(response.rect());
            changed = response.changed();
        });
        gui.end_frame();
        (rect.expect("rect slider"), changed)
    };

    let (rect, _) = run(&mut gui, Input::default(), &mut volume);
    // Track berada di sisi kiri rect dengan lebar 180px.
    let y = rect.center().y;
    let start = Vec2::new(rect.min.x + 18.0, y); // ~10% track
    run(&mut gui, press_at(start), &mut volume);
    assert!((volume - 1.0).abs() < 0.2, "volume={volume}");

    // Seret jauh melewati ujung kanan: nilai di-clamp ke maksimum.
    let mut drag = input_at(Vec2::new(rect.min.x + 1000.0, y));
    drag.mouse_down[0] = true;
    let (_, changed) = run(&mut gui, drag, &mut volume);
    assert!(changed);
    assert_eq!(volume, 10.0);

    // Seret melewati ujung kiri: clamp ke minimum.
    let mut drag = input_at(Vec2::new(rect.min.x - 1000.0, y));
    drag.mouse_down[0] = true;
    run(&mut gui, drag, &mut volume);
    assert_eq!(volume, 0.0);

    run(&mut gui, release_at(start), &mut volume);
}

#[test]
fn slider_int_rounds_to_integer() {
    let mut gui = FoxGui::new();
    let mut count = 0_i32;
    gui.begin_frame(Input::default());
    gui.window("Uji").show(|gui| {
        gui.slider_int("Jumlah", &mut count, 0..=10);
    });
    gui.end_frame();
    assert_eq!(count, 0);
}

#[test]
fn text_input_typing_backspace_and_cursor() {
    let mut gui = FoxGui::new();
    let mut name = String::new();

    let run = |gui: &mut FoxGui, input: Input, name: &mut String| {
        gui.begin_frame(input);
        let mut rect = None;
        let mut changed = false;
        let mut focused = false;
        gui.window("Uji").show(|gui| {
            let response = gui.text_input("Nama", name);
            rect = Some(response.rect());
            changed = response.changed();
            focused = response.focused();
        });
        gui.end_frame();
        (rect.expect("rect field"), changed, focused)
    };

    // Tanpa fokus, ketikan tidak masuk.
    let typing = Input::default().with_text_input("abaikan");
    let (rect, changed, focused) = run(&mut gui, typing, &mut name);
    assert!(!changed && !focused);
    assert_eq!(name, "");

    // Klik field untuk fokus.
    let click_pos = Vec2::new(rect.min.x + 20.0, rect.center().y);
    run(&mut gui, press_at(click_pos), &mut name);
    let (_, _, focused) = run(&mut gui, release_at(click_pos), &mut name);
    assert!(focused);
    assert!(gui.wants_keyboard_input());

    // Mengetik.
    let typing = Input::default().with_text_input("Halo");
    let (_, changed, _) = run(&mut gui, typing, &mut name);
    assert!(changed);
    assert_eq!(name, "Halo");

    // Backspace menghapus karakter terakhir.
    let mut backspace = Input::default();
    backspace.keys_pressed.push(Key::Backspace);
    run(&mut gui, backspace, &mut name);
    assert_eq!(name, "Hal");

    // Panah kiri lalu menyisipkan di tengah.
    let mut left = Input::default();
    left.keys_pressed.push(Key::Left);
    run(&mut gui, left, &mut name);
    let typing = Input::default().with_text_input("X");
    run(&mut gui, typing, &mut name);
    assert_eq!(name, "HaXl");

    // Escape melepas fokus.
    let mut escape = Input::default();
    escape.keys_pressed.push(Key::Escape);
    let (_, _, focused) = run(&mut gui, escape, &mut name);
    assert!(!focused);
}

#[test]
fn same_display_label_with_different_hash_id_are_distinct() {
    let mut gui = FoxGui::new();

    let run = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut first = None;
        let mut second = None;
        gui.window("Uji").show(|gui| {
            first = Some(gui.button("Simpan##a"));
            second = Some(gui.button("Simpan##b"));
        });
        gui.end_frame();
        (first.expect("tombol a"), second.expect("tombol b"))
    };

    let (first, second) = run(&mut gui, Input::default());
    assert_ne!(first.id(), second.id(), "Id harus berbeda lewat ##");

    // Klik tombol kedua saja.
    run(&mut gui, press_at(second.rect().center()));
    let (first, second) = run(&mut gui, release_at(second.rect().center()));
    assert!(!first.clicked());
    assert!(second.clicked());
}

#[test]
fn push_id_scopes_separate_identical_labels() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.push_id("grup_a");
    let id_a = gui.make_id("Tombol");
    gui.pop_id();
    gui.push_id("grup_b");
    let id_b = gui.make_id("Tombol");
    gui.pop_id();
    gui.end_frame();
    assert_ne!(id_a, id_b);
}
