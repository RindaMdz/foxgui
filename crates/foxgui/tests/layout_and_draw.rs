//! Integration test layout, window, dan draw list.

use foxgui::{DrawCommand, FoxGui, Input, MouseButton, Vec2};

#[test]
fn draw_list_is_not_empty_and_clips_are_balanced() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    if gui.window("Demo Window").begin() {
        gui.label("Hello from FoxGui!");
        gui.button("Click Me");
        let mut enabled = true;
        gui.checkbox("Enabled", &mut enabled);
        gui.separator();
        gui.window_end();
    }
    let draw_data = gui.end_frame();

    assert!(!draw_data.is_empty());
    let summary = draw_data.draw_list.summary();
    assert!(
        summary.rects >= 3,
        "window, title, tombol, checkbox: {summary}"
    );
    assert!(
        summary.texts >= 4,
        "judul + label + tombol + checkbox: {summary}"
    );
    assert!(summary.lines >= 1, "separator: {summary}");
    assert_eq!(
        summary.push_clips, summary.pop_clips,
        "PushClip harus selalu diimbangi PopClip"
    );
    assert!(summary.push_clips >= 1, "konten window harus di-clip");

    // Teks yang tampil tidak mengandung bagian identitas ##.
    let texts: Vec<&str> = draw_data
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"Hello from FoxGui!"));
    assert!(texts.contains(&"Click Me"));
}

#[test]
fn horizontal_layout_places_widgets_side_by_side() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let mut rects = Vec::new();
    gui.window("Uji").show(|gui| {
        gui.horizontal(|gui| {
            rects.push(gui.button("Kiri").rect());
            rects.push(gui.button("Kanan").rect());
        });
        // Widget sesudah baris horizontal kembali ke kiri, di bawah baris.
        rects.push(gui.button("Bawah").rect());
    });
    gui.end_frame();

    let (left, right, below) = (rects[0], rects[1], rects[2]);
    assert_eq!(left.min.y, right.min.y, "sebaris: Y sama");
    assert!(
        right.min.x > left.min.x + left.width(),
        "kanan di sebelah kanan kiri"
    );
    assert_eq!(below.min.x, left.min.x, "kembali ke tepi kiri");
    assert!(
        below.min.y > left.min.y + left.height(),
        "di bawah baris horizontal"
    );
}

#[test]
fn vertical_layout_stacks_widgets() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let mut rects = Vec::new();
    gui.window("Uji").show(|gui| {
        rects.push(gui.label("Satu").rect());
        rects.push(gui.label("Dua").rect());
    });
    gui.end_frame();
    assert_eq!(rects[0].min.x, rects[1].min.x);
    assert!(rects[1].min.y > rects[0].min.y);
}

#[test]
fn window_title_bar_can_be_dragged() {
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

    // Tekan title bar (window bawaan mulai di (20,20), title di atas konten).
    let grab = Vec2::new(before.x + 10.0, 35.0);
    let mut press = Input::default().with_mouse_pos(grab);
    press.press_mouse(MouseButton::Left);
    label_pos(&mut gui, press);

    // Seret +50, +30 lalu lepas.
    let drag_pos = Vec2::new(grab.x + 50.0, grab.y + 30.0);
    let mut drag = Input::default().with_mouse_pos(drag_pos);
    drag.mouse_down[0] = true;
    let during = label_pos(&mut gui, drag);
    let mut release = Input::default().with_mouse_pos(drag_pos);
    release.release_mouse(MouseButton::Left);
    let after = label_pos(&mut gui, release);

    assert_eq!(during, Vec2::new(before.x + 50.0, before.y + 30.0));
    assert_eq!(after, during, "posisi bertahan setelah dilepas");
}

#[test]
fn scrolling_inside_window_moves_content_up() {
    let mut gui = FoxGui::new();

    let label_y = |gui: &mut FoxGui, input: Input| {
        gui.begin_frame(input);
        let mut rect = None;
        gui.window("Gulir").show(|gui| {
            rect = Some(gui.label("Konten").rect());
            for i in 0..30 {
                gui.label(&format!("Baris {i}"));
            }
        });
        gui.end_frame();
        rect.expect("rect label").min.y
    };

    let before = label_y(&mut gui, Input::default());
    // Mouse di dalam window, gulir ke bawah satu satuan.
    let scroll = Input::default()
        .with_mouse_pos(Vec2::new(100.0, 100.0))
        .with_scroll_delta(Vec2::new(0.0, 1.0));
    let after = label_y(&mut gui, scroll);
    assert!(after < before, "konten bergerak naik: {before} -> {after}");
}

#[test]
fn custom_widget_via_trait() {
    use foxgui::{Button, Label};

    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window("Uji").show(|gui| {
        gui.add(Label::new("Lewat trait Widget"));
        let response = gui.add(Button::new("Tombol trait"));
        assert!(!response.clicked());
    });
    let draw_data = gui.end_frame();
    assert!(!draw_data.is_empty());
}

#[test]
fn recycled_draw_data_reuses_buffer_capacity() {
    let mut gui = FoxGui::new();
    let build = |gui: &mut FoxGui| {
        gui.begin_frame(Input::default());
        gui.window("Demo").show(|gui| {
            gui.label("Hello");
            gui.button("Save");
            gui.button("Cancel");
        });
        gui.end_frame()
    };
    let first = build(&mut gui);
    let first_len = first.len();
    assert!(first_len > 0);
    gui.recycle_draw_data(first);
    let second = build(&mut gui);
    assert_eq!(second.len(), first_len);
    assert!(
        second.draw_list.capacity() >= first_len,
        "recycled buffer should keep its capacity"
    );
}
