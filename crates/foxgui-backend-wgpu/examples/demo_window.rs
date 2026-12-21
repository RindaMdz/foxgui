//! A real FoxGui window demo: wgpu + winit backend.
//!
//! Run:
//! `cargo run -p foxgui-backend-wgpu --example demo_window`
//!
//! Things to try: drag the title bar to move a window, click the
//! chevron on the right of the title bar (or double-click the
//! title bar) to collapse it, drag the right/bottom edge or the
//! corner to resize, and scroll the first window's long content
//! with the mouse wheel or its scrollbar. Clicking a checkbox
//! label toggles it, a text-input label focuses it, and a slider
//! label only focuses it (drag the track to change the value).
//! In the text field, drag or Shift+arrows to select text,
//! double-click selects a word, and Ctrl/Cmd+A selects all.
//!
//! For a headless smoke test (for example under Xvfb), set
//! `FOXGUI_DEMO_FRAMES=30` so the demo exits by itself after
//! drawing 30 frames.

use foxgui::Vec2;
use foxgui_backend_wgpu::{try_run, AppConfig};

fn main() {
    let max_frames = std::env::var("FOXGUI_DEMO_FRAMES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok());

    let mut clicks = 0u32;
    let mut enabled = true;
    let mut volume = 0.5f32;
    let mut count = 3i32;
    let mut name = String::from("FoxGui");

    let result = try_run(
        AppConfig {
            title: "FoxGui — Demo Window".to_string(),
            max_frames,
            ..AppConfig::default()
        },
        move |gui| {
            // initial_*: after the first frame, position and size
            // belong to the user (draggable/resizable, persistent).
            gui.window("Demo FoxGui")
                .initial_position(Vec2::new(40.0, 40.0))
                .initial_size(Vec2::new(460.0, 360.0))
                .show(|gui| {
                    gui.label("Hello from FoxGui! Drag the title bar to move.");
                    gui.label("Right chevron / double-click title: collapse.");
                    gui.label("Drag the right edge, bottom edge, or corner: resize.");
                    gui.label("Text field: drag / Shift+arrows / Ctrl+A selects.");
                    gui.separator();

                    if gui.button("Click me").clicked() {
                        clicks += 1;
                    }
                    gui.label(&format!("Button clicked {clicks} times"));

                    gui.checkbox("Enabled (label click works too)", &mut enabled);
                    gui.slider("Volume", &mut volume, 0.0..=1.0);
                    gui.slider_int("Count", &mut count, 0..=10);
                    gui.text_input("Name", &mut name);
                    gui.label(&format!(
                        "Enabled: {enabled}, volume: {volume:.2}, count: {count}, name: {name}"
                    ));
                    gui.separator();

                    // Long content so the scrollbar shows and
                    // scrolling clamps to the content bounds.
                    gui.label("Long content for the scrollbar:");
                    for i in 1..=30 {
                        gui.label(&format!("Content line {i}"));
                    }
                });

            gui.window("Second Window")
                .initial_position(Vec2::new(560.0, 80.0))
                .initial_size(Vec2::new(300.0, 180.0))
                .show(|gui| {
                    gui.label("Drag this window over the first one:");
                    gui.label("only the topmost window receives clicks and scroll.");
                    gui.label("This window can also collapse and resize.");
                    if gui.button("Second window button").clicked() {
                        clicks += 100;
                    }
                });
        },
    );
    if let Err(error) = result {
        eprintln!("demo_window: {error}");
        std::process::exit(1);
    }
}
