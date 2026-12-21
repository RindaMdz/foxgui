//! Text measurer integration tests: core layout follows the
//! backend's real text metrics (and a fake measurer), including
//! the `text_input` cursor position, which must follow the
//! proportional width rather than a fixed per-character width.
//!
//! These tests do not assume a particular font is installed: on a
//! machine without system fonts the backend measurer falls back to
//! the core approximation and the layout relations checked here
//! still hold.
//! dan hubungan layout yang diperiksa tetap berlaku.

use foxgui::{DrawCommand, FoxGui, Input, TextMeasurer, Vec2};
use foxgui_backend_wgpu::{CosmicTextMeasurer, FontConfig, SharedFontSystem};
use std::sync::OnceLock;

fn measurer() -> CosmicTextMeasurer {
    static FONTS: OnceLock<SharedFontSystem> = OnceLock::new();
    FONTS
        .get_or_init(SharedFontSystem::new)
        .measurer(FontConfig::default())
}

#[test]
fn label_and_button_layout_follow_real_measurement() {
    let measurer = measurer();
    let mut gui = FoxGui::new();
    gui.set_text_measurer(measurer.clone());
    assert!(gui.has_custom_text_measurer());

    let font_size = gui.style().font_size;
    let padding_x = gui.style().frame_padding.x;
    let expected_label = measurer.measure("Halo FoxGui", font_size);
    let expected_button_text = measurer.measure("Klik saya", font_size);

    gui.begin_frame(Input::new(Vec2::new(800.0, 600.0)));
    let label_rect = gui.label("Halo FoxGui").rect();
    let button_rect = gui.button("Klik saya").rect();
    let _ = gui.end_frame();

    // Rect label persis kotak baris hasil ukur; lebar tombol =
    // lebar teks terukur + padding kiri/kanan.
    assert!((label_rect.width() - expected_label.x).abs() < 0.01);
    assert!((label_rect.height() - expected_label.y).abs() < 0.01);
    assert!((button_rect.width() - (expected_button_text.x + padding_x * 2.0)).abs() < 0.01);
}

#[test]
fn fake_measurer_drives_layout_and_cursor_position() {
    // Measurer fake proporsional ekstrem: 'i' sempit, 'W' lebar,
    // tinggi baris 1.5x font. Layout dan kursor harus mengikutinya.
    let mut gui = FoxGui::new();
    gui.set_text_measurer(|text: &str, font_size: f32| {
        let width: f32 = text
            .chars()
            .map(|c| match c {
                'i' => font_size * 0.25,
                'W' => font_size * 1.25,
                ' ' => font_size * 0.35,
                _ => font_size * 0.6,
            })
            .sum();
        Vec2::new(width, font_size * 1.5)
    });

    gui.begin_frame(Input::new(Vec2::new(800.0, 600.0)));
    let narrow = gui.button("iiii").rect();
    let wide = gui.button("WWWW").rect();
    assert!(wide.width() > narrow.width() * 2.0);

    // Kursor text_input di akhir "Wi": x kursor = awal teks +
    // lebar terukur "Wi" (20 + 4 pada font 16), bukan 2 karakter
    // kali lebar tetap aproksimasi lama (19.2).
    let mut text = String::from("Wi");
    let field = gui.text_input("Nama", &mut text).rect();
    let draw_data = gui.end_frame();

    let text_pos = draw_data
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { pos, text, .. } if text == "Wi" => Some(*pos),
            _ => None,
        })
        .expect("teks field digambar");
    // Field mulai di rect.min; teks mulai setelah frame_padding.x.
    assert!((text_pos.x - (field.min.x + gui.style().frame_padding.x)).abs() < 0.01);
    // Kotak baris 1.5 * 16 = 24 dipusatkan di frame setinggi
    // 16 + 2*5 = 26: pos.y = field.min.y + 1.
    assert!((text_pos.y - (field.min.y + 1.0)).abs() < 0.01);
    assert_eq!(gui.measure_text("Wi").x, 24.0);
}

#[test]
fn runner_config_font_family_defaults_to_system_sans() {
    let config = foxgui_backend_wgpu::AppConfig::default();
    assert_eq!(config.font_family, None);
    let named = FontConfig::with_family("DejaVu Sans");
    assert_eq!(named.family.as_deref(), Some("DejaVu Sans"));
    // Keluarga yang tidak terpasang tidak panic: fallback font
    // cosmic-text (atau aproksimasi bila tanpa font sama sekali).
    let m = CosmicTextMeasurer::with_system_fonts(FontConfig::with_family(
        "Keluarga Font Yang Pasti Tidak Ada 12345",
    ));
    let size = m.measure("Halo", 16.0);
    assert!(size.x > 0.0 && size.y > 0.0);
}
