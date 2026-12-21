//! Simulated-interaction demo: with no real window, this injects
//! mouse/keyboard input frame by frame — exactly what a platform
//! backend would do — and prints how the UI reacts.
//!
//! Simulation order: click the button, toggle the checkbox, drag
//! the slider, click the text field and type.
//!
//! Run: `cargo run --example demo`

use foxgui::{FoxGui, Input, Key, MouseButton, Rect, Vec2};

/// Demo application state.
struct App {
    clicks: u32,
    enabled: bool,
    volume: f32,
    name: String,
}

/// Widget rects from the last frame, used to aim the simulated
/// mouse at the right widget on the next frame.
#[derive(Default, Clone, Copy)]
struct Rects {
    button: Option<Rect>,
    checkbox: Option<Rect>,
    slider: Option<Rect>,
    text_field: Option<Rect>,
}

/// Builds one frame of UI and returns the widget rects.
fn build_ui(gui: &mut FoxGui, app: &mut App) -> Rects {
    let mut rects = Rects::default();
    gui.window("Demo FoxGui")
        .size(Vec2::new(440.0, 300.0))
        .show(|gui| {
            gui.label("Simulated interaction demo");
            gui.separator();

            let button = gui.button("Click me");
            if button.clicked() {
                app.clicks += 1;
                println!("  -> button clicked (total {})", app.clicks);
            }
            rects.button = Some(button.rect());

            let checkbox = gui.checkbox("Enabled", &mut app.enabled);
            if checkbox.changed() {
                println!("  -> checkbox is now {}", app.enabled);
            }
            rects.checkbox = Some(checkbox.rect());

            let slider = gui.slider("Volume", &mut app.volume, 0.0..=1.0);
            if slider.changed() {
                println!("  -> volume is now {:.2}", app.volume);
            }
            rects.slider = Some(slider.rect());

            let text = gui.text_input("Name", &mut app.name);
            if text.changed() {
                println!("  -> name is now {:?}", app.name);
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

/// A full click = a press frame + a release frame at one point.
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

    println!("1) Initial frame to learn widget positions");
    let rects = frame(&mut gui, &mut app, Input::default());

    println!("2) Click the button");
    let button_center = rects.button.expect("button rect").center();
    let rects = click(&mut gui, &mut app, button_center);

    println!("3) Click the checkbox");
    let checkbox_center = rects.checkbox.expect("rect checkbox").center();
    let rects = click(&mut gui, &mut app, checkbox_center);

    println!("4) Drag the slider to ~80%");
    let slider_rect = rects.slider.expect("rect slider");
    // The slider track is on the left of the rect, 180px wide.
    let drag_start = Vec2::new(slider_rect.min.x + 10.0, slider_rect.center().y);
    let drag_end = Vec2::new(slider_rect.min.x + 144.0, slider_rect.center().y);
    frame(&mut gui, &mut app, press_at(drag_start));
    let mut drag_input = input_at(drag_end);
    drag_input.mouse_down[0] = true;
    frame(&mut gui, &mut app, drag_input);
    let rects = frame(&mut gui, &mut app, release_at(drag_end));

    println!("5) Click the text field, type \"Fox\" + Backspace + \"xGui\"");
    let field_rect = rects.text_field.expect("text field rect");
    let field_click = Vec2::new(field_rect.min.x + 20.0, field_rect.center().y);
    click(&mut gui, &mut app, field_click);

    let typing = Input::default().with_text_input("Fox");
    frame(&mut gui, &mut app, typing);

    let mut backspace = Input::default();
    backspace.keys_pressed.push(Key::Backspace);
    frame(&mut gui, &mut app, backspace);

    let typing = Input::default().with_text_input("xGui");
    frame(&mut gui, &mut app, typing);

    println!("\nFinal state:");
    println!("  clicks  = {}", app.clicks);
    println!("  enabled = {}", app.enabled);
    println!("  volume  = {:.2}", app.volume);
    println!("  name    = {:?}", app.name);
}
