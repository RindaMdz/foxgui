//! Demo interaksi tersimulasi: tanpa window sungguhan, contoh ini
//! menyuntikkan input mouse/keyboard frame demi frame — persis seperti
//! yang akan dilakukan backend platform — lalu mencetak reaksi UI.
//!
//! Urutan simulasi: klik tombol, toggle checkbox, seret slider,
//! klik field teks dan mengetik.
//!
//! Jalankan: `cargo run --example demo`

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Vec2};

/// State aplikasi demo.
struct App {
    clicks: u32,
    enabled: bool,
    volume: f32,
    name: String,
}

/// Rect widget pada frame terakhir, dipakai untuk mengarahkan mouse
/// simulasi ke widget yang tepat pada frame berikutnya.
#[derive(Default, Clone, Copy)]
struct Rects {
    button: Option<Rect>,
    checkbox: Option<Rect>,
    slider: Option<Rect>,
    text_field: Option<Rect>,
}

/// Membangun UI satu frame dan mengembalikan rect widget-widgetnya.
fn build_ui(gui: &mut FoxGui, app: &mut App) -> Rects {
    let mut rects = Rects::default();
    gui.window("Demo FoxGui")
        .size(Vec2::new(440.0, 300.0))
        .show(|gui| {
            gui.label("Demo interaksi tersimulasi");
            gui.separator();

            let button = gui.button("Klik saya");
            if button.clicked() {
                app.clicks += 1;
                println!("  -> tombol diklik (total {})", app.clicks);
            }
            rects.button = Some(button.rect());

            let checkbox = gui.checkbox("Aktif", &mut app.enabled);
            if checkbox.changed() {
                println!("  -> checkbox menjadi {}", app.enabled);
            }
            rects.checkbox = Some(checkbox.rect());

            let slider = gui.slider("Volume", &mut app.volume, 0.0..=1.0);
            if slider.changed() {
                println!("  -> volume menjadi {:.2}", app.volume);
            }
            rects.slider = Some(slider.rect());

            let text = gui.text_input("Nama", &mut app.name);
            if text.changed() {
                println!("  -> nama menjadi {:?}", app.name);
            }
            rects.text_field = Some(text.rect());
        });
    rects
}

fn frame(gui: &mut FoxGui, app: &mut App, input: Input) -> Rects {
    gui.begin_frame(input);
    let rects = build_ui(gui, app);
    let draw_data = gui.end_frame();
    assert!(!draw_data.is_empty());
    rects
}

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

/// Klik penuh = frame tekan + frame lepas di titik yang sama.
fn click(gui: &mut FoxGui, app: &mut App, pos: Vec2) -> Rects {
    frame(gui, app, press_at(pos));
    frame(gui, app, release_at(pos))
}

fn main() {
    let mut gui = FoxGui::new();
    let mut app = App {
        clicks: 0,
        enabled: false,
        volume: 0.25,
        name: String::new(),
    };

    println!("1) Frame awal untuk mengetahui posisi widget");
    let rects = frame(&mut gui, &mut app, Input::default());

    println!("2) Klik tombol");
    let button_center = rects.button.expect("rect tombol").center();
    let rects = click(&mut gui, &mut app, button_center);

    println!("3) Klik checkbox");
    let checkbox_center = rects.checkbox.expect("rect checkbox").center();
    let rects = click(&mut gui, &mut app, checkbox_center);

    println!("4) Seret slider ke ~80%");
    let slider_rect = rects.slider.expect("rect slider");
    // Track slider berada di sisi kiri rect, lebarnya 180px.
    let drag_start = Vec2::new(slider_rect.min.x + 10.0, slider_rect.center().y);
    let drag_end = Vec2::new(slider_rect.min.x + 144.0, slider_rect.center().y);
    frame(&mut gui, &mut app, press_at(drag_start));
    let mut drag_input = input_at(drag_end);
    drag_input.mouse_down[0] = true;
    frame(&mut gui, &mut app, drag_input);
    let rects = frame(&mut gui, &mut app, release_at(drag_end));

    println!("5) Klik field teks lalu mengetik \"Fox\" + Backspace + \"xGui\"");
    let field_rect = rects.text_field.expect("rect field teks");
    let field_click = Vec2::new(field_rect.min.x + 20.0, field_rect.center().y);
    click(&mut gui, &mut app, field_click);

    let typing = Input::default().with_text_input("Fox");
    frame(&mut gui, &mut app, typing);

    let mut backspace = Input::default();
    backspace.keys_pressed.push(Key::Backspace);
    frame(&mut gui, &mut app, backspace);

    let typing = Input::default().with_text_input("xGui");
    frame(&mut gui, &mut app, typing);

    println!("\nState akhir:");
    println!("  clicks  = {}", app.clicks);
    println!("  enabled = {}", app.enabled);
    println!("  volume  = {:.2}", app.volume);
    println!("  name    = {:?}", app.name);
}
