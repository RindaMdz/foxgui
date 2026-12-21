//! All basic widgets in one window, run for a few headless frames
//! with ordinary application state (bool, f32, String).
//!
//! Run: `cargo run --example basic_widgets`

use foxgui::{FoxGui, Input};

fn main() {
    let mut gui = FoxGui::new();

    // State is owned by the application, not the library. That is
    // the heart of immediate-mode GUI.
    let mut enabled = true;
    let mut volume = 0.6_f32;
    let mut count = 3_i32;
    let mut name = String::from("Rinda");
    let mut clicks = 0_u32;

    // A few frames, to show the UI is redescribed every frame and
    // produces a fresh draw list each time.
    for frame in 1..=3 {
        gui.begin_frame(Input::default());

        gui.window("Basic Widgets")
            .size(foxgui::Vec2::new(420.0, 340.0))
            .show(|gui| {
                gui.label("Hello from FoxGui!");
                gui.separator();

                gui.horizontal(|gui| {
                    if gui.button("Add").clicked() {
                        clicks += 1;
                    }
                    if gui.button("Reset##reset_clicks").clicked() {
                        clicks = 0;
                    }
                    gui.label(&format!("clicks: {clicks}"));
                });

                gui.checkbox("Enabled", &mut enabled);
                if gui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
                    println!("volume changed to {volume:.2}");
                }
                gui.slider_int("Count", &mut count, 0..=10);
                gui.text_input("Name", &mut name);

                gui.separator();
                gui.label(&format!(
                    "enabled={enabled} volume={volume:.2} count={count} name={name:?}"
                ));
            });

        let draw_data = gui.end_frame();
        println!(
            "frame {frame}: {} draw command ({})",
            draw_data.len(),
            draw_data.draw_list.summary()
        );
    }

    println!("\nFinal application state:");
    println!("  enabled = {enabled}");
    println!("  volume  = {volume:.2}");
    println!("  count   = {count}");
    println!("  name    = {name:?}");
    println!("  clicks  = {clicks}");
}
