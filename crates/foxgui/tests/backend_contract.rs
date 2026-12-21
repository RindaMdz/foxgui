//! Backend contract tests (DPI, colors, TextMeasurer,
//! non_exhaustive) and lifecycle guards.
//!
//! Lifecycle tests use `#[should_panic]`: the guards are enforced
//! with `assert!` in all builds, so behavior is the same in debug
//! and release.
//! debug dan release.

use foxgui::{Color, DrawCommand, FoxGui, Input, TextMeasurer, Vec2};

// ---------------------------------------------------------------------
// DPI / pixels_per_point
// ---------------------------------------------------------------------

#[test]
fn pixels_per_point_defaults_to_one_and_flows_to_draw_data() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.label("Halo");
    let draw_data = gui.end_frame();
    assert_eq!(draw_data.pixels_per_point, 1.0);

    gui.begin_frame(Input::default().with_pixels_per_point(2.0));
    gui.label("Halo");
    let draw_data = gui.end_frame();
    assert_eq!(draw_data.pixels_per_point, 2.0);
    // Geometri tetap logis: core tidak mengalikan apa pun dengan DPI.
    assert_eq!(draw_data.window_size, Vec2::new(800.0, 600.0));
}

#[test]
fn invalid_pixels_per_point_is_sanitized_to_one() {
    for invalid in [f32::NAN, f32::INFINITY, 0.0, -2.0] {
        let input = Input::default().with_pixels_per_point(invalid);
        assert_eq!(input.effective_pixels_per_point(), 1.0);

        let mut gui = FoxGui::new();
        gui.begin_frame(input);
        // Nilai yang disimpan core pun sudah bersih.
        assert_eq!(gui.input().pixels_per_point, 1.0);
        let draw_data = gui.end_frame();
        assert_eq!(draw_data.pixels_per_point, 1.0);
    }
}

// ---------------------------------------------------------------------
// Warna: sRGB, alpha lurus, konversi linear
// ---------------------------------------------------------------------

#[test]
fn color_arrays_follow_srgb_contract() {
    let color = Color::rgba(128, 255, 0, 128);
    // to_f32_array: sRGB apa adanya, tanpa konversi gamma.
    assert_eq!(
        color.to_f32_array(),
        [128.0 / 255.0, 1.0, 0.0, 128.0 / 255.0]
    );
    // to_linear_f32_array: RGB dikonversi sRGB -> linear
    // (128/255 sRGB ~= 0.2158 linear), alpha lurus apa adanya.
    let linear = color.to_linear_f32_array();
    assert!(
        (linear[0] - 0.2158).abs() < 0.001,
        "linear[0]={}",
        linear[0]
    );
    assert_eq!(linear[1], 1.0);
    assert_eq!(linear[2], 0.0);
    assert_eq!(linear[3], 128.0 / 255.0);
    assert_eq!(Color::WHITE.to_linear_f32_array(), [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(Color::BLACK.to_linear_f32_array(), [0.0, 0.0, 0.0, 1.0]);
}

// ---------------------------------------------------------------------
// TextMeasurer
// ---------------------------------------------------------------------

/// Measurer uji: setiap karakter selebar `font_size`, tinggi 1.5x.
struct WideMeasurer;

impl TextMeasurer for WideMeasurer {
    fn measure(&self, text: &str, font_size: f32) -> Vec2 {
        Vec2::new(text.chars().count() as f32 * font_size, font_size * 1.5)
    }
}

#[test]
fn custom_measurer_drives_widget_layout() {
    let mut gui = FoxGui::new();
    assert!(!gui.has_custom_text_measurer());

    // Bawaan: 4 karakter * 0.6 * 16 = 38.4.
    gui.begin_frame(Input::default());
    let default_label = gui.label("Halo");
    let _ = gui.end_frame();
    assert_eq!(default_label.rect().width(), 38.4);
    assert_eq!(default_label.rect().height(), 16.0);

    // Kustom: 4 karakter * 16 = 64 lebar, 24 tinggi — label dan button
    // (yang memakai measure_text yang sama) ikut berubah.
    gui.set_text_measurer(WideMeasurer);
    assert!(gui.has_custom_text_measurer());
    gui.begin_frame(Input::default());
    let custom_label = gui.label("Halo");
    let custom_button = gui.button("Halo");
    let _ = gui.end_frame();
    assert_eq!(custom_label.rect().width(), 64.0);
    assert_eq!(custom_label.rect().height(), 24.0);
    // Button = teks + padding horizontal 2 * 10.
    assert_eq!(custom_button.rect().width(), 84.0);

    // Dilepas: kembali ke aproksimasi bawaan.
    gui.clear_text_measurer();
    assert!(!gui.has_custom_text_measurer());
    assert_eq!(gui.measure_text("Halo").x, 38.4);
}

#[test]
fn closure_and_boxed_measurers_are_accepted() {
    let mut gui = FoxGui::new();
    gui.set_text_measurer(|text: &str, font_size: f32| {
        Vec2::new(text.len() as f32 * font_size * 0.5, font_size)
    });
    assert_eq!(gui.measure_text("halo").x, 32.0);

    gui.set_text_measurer_boxed(Box::new(WideMeasurer));
    assert_eq!(gui.measure_text("halo").x, 64.0);
    assert_eq!(gui.measure_text_at("halo", 10.0), Vec2::new(40.0, 15.0));
}

#[test]
fn broken_measurer_output_is_sanitized() {
    let mut gui = FoxGui::new();
    gui.set_text_measurer(|_: &str, _: f32| Vec2::new(f32::NAN, -5.0));
    // Lebar NaN -> 0, tinggi negatif -> font_size aktif.
    assert_eq!(gui.measure_text("halo"), Vec2::new(0.0, 16.0));

    gui.begin_frame(Input::default());
    let label = gui.label("Halo");
    let draw_data = gui.end_frame();
    assert!(label.rect().width().is_finite());
    assert!(draw_data
        .commands()
        .iter()
        .all(|command| !matches!(command, DrawCommand::Text { pos, .. } if !pos.x.is_finite())));
}

// ---------------------------------------------------------------------
// non_exhaustive: backend match dengan wildcard
// ---------------------------------------------------------------------

#[test]
fn backend_style_match_with_wildcard_compiles_and_runs() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default().with_pixels_per_point(2.0));
    if gui.window("Demo").begin() {
        gui.label("Halo");
        gui.window_end();
    }
    let draw_data = gui.end_frame();

    // Pola yang wajib dipakai backend: tangani yang dikenal, abaikan
    // sisanya lewat wildcard (DrawCommand #[non_exhaustive]).
    let mut known = 0;
    for command in draw_data.commands() {
        match command {
            DrawCommand::Rect { .. }
            | DrawCommand::Circle { .. }
            | DrawCommand::Line { .. }
            | DrawCommand::Text { .. }
            | DrawCommand::PushClip { .. }
            | DrawCommand::PopClip => known += 1,
            _ => {}
        }
    }
    assert_eq!(known, draw_data.len());
}

// ---------------------------------------------------------------------
// Guard lifecycle (S1): panic jelas di semua build
// ---------------------------------------------------------------------

#[test]
#[should_panic(expected = "called outside a frame")]
fn widget_outside_frame_panics() {
    let mut gui = FoxGui::new();
    gui.button("Klik");
}

#[test]
#[should_panic(expected = "called outside a frame")]
fn window_outside_frame_panics() {
    let mut gui = FoxGui::new();
    let _ = gui.window("Demo").begin();
}

#[test]
#[should_panic(expected = "begin_frame called twice")]
fn double_begin_frame_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.begin_frame(Input::default());
}

#[test]
#[should_panic(expected = "end_frame called without an active begin_frame")]
fn end_frame_without_begin_panics() {
    let mut gui = FoxGui::new();
    let _ = gui.end_frame();
}

#[test]
#[should_panic(expected = "end_frame called without an active begin_frame")]
fn double_end_frame_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    let _ = gui.end_frame();
    let _ = gui.end_frame();
}

#[test]
#[should_panic(expected = "window_end without an open window")]
fn window_end_without_begin_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.window_end();
}

#[test]
#[should_panic(expected = "pop_id without a matching push_id")]
fn unbalanced_pop_id_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.pop_id();
}

#[test]
#[should_panic(expected = "without a matching begin")]
fn unbalanced_end_horizontal_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.end_horizontal();
}

#[test]
#[should_panic(expected = "unbalanced layout direction")]
fn mismatched_layout_direction_panics() {
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    gui.begin_horizontal();
    gui.end_vertical();
}

#[test]
fn queries_are_allowed_outside_frame() {
    let mut gui = FoxGui::new();
    // Query murni tidak panic di luar frame.
    assert_eq!(gui.measure_text("Halo").x, 38.4);
    assert!(!gui.wants_mouse_input());
    assert!(!gui.wants_keyboard_input());
    assert_eq!(gui.frame_count(), 0);
    gui.clear_focus();
}

#[test]
fn unclosed_window_is_auto_closed_by_end_frame() {
    // Jaring pengaman terdokumentasi: lupa window_end tidak membocorkan
    // clip — pasangan PushClip/PopClip tetap seimbang.
    let mut gui = FoxGui::new();
    gui.begin_frame(Input::default());
    assert!(gui.window("Demo").begin());
    gui.label("Halo");
    // window_end sengaja dilupakan.
    let draw_data = gui.end_frame();
    let summary = draw_data.draw_list.summary();
    assert_eq!(summary.push_clips, summary.pop_clips);
    assert!(summary.push_clips > 0);

    // Frame berikutnya bersih dan dapat dipakai normal.
    gui.begin_frame(Input::default());
    gui.label("Lagi");
    let _ = gui.end_frame();
}
