//! The simplest example: one window, one label, one button.
//!
//! There is no renderer backend here, so this runs *headless*: it
//! builds one frame and prints the resulting draw commands. A real
//! backend would draw those commands to the screen. The closure
//! `show(...)` form is FoxGui's primary window style.
//!
//! Run: `cargo run --example hello_world`

use foxgui::{FoxGui, Input};

fn main() {
    let mut gui = FoxGui::new();
    let mut enabled = true;

    // Empty input: in a real application a platform backend (for
    // example winit) fills in mouse position, buttons, and window
    // size every frame.
    gui.begin_frame(Input::default());

    gui.window("Demo Window").show(|gui| {
        gui.label("Hello from FoxGui!");

        if gui.button("Click Me").clicked() {
            println!("Button clicked");
        }

        gui.checkbox("Enabled", &mut enabled);
    });

    let draw_data = gui.end_frame();

    println!("FoxGui hello_world (headless)");
    println!("  drawing area size  : {:?}", draw_data.window_size);
    println!("  draw command count : {}", draw_data.len());
    println!("  summary            : {}", draw_data.draw_list.summary());
    println!("  checkbox enabled   : {enabled}");
    println!("\nDraw commands this frame:");
    for (index, command) in draw_data.commands().iter().enumerate() {
        println!("  {index:>2}. {command:?}");
    }
}
