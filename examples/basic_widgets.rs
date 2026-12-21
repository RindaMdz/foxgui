//! Semua widget dasar dalam satu window, dijalankan beberapa frame
//! headless dengan state aplikasi biasa (bool, f32, String).
//!
//! Jalankan: `cargo run --example basic_widgets`

use foxgui::{FoxGui, Input};

fn main() {
    let mut gui = FoxGui::new();

    // State dimiliki aplikasi, bukan library. Inti immediate-mode GUI.
    let mut enabled = true;
    let mut volume = 0.6_f32;
    let mut count = 3_i32;
    let mut name = String::from("Rinda");
    let mut clicks = 0_u32;

    // Beberapa frame untuk menunjukkan bahwa UI dideskripsikan ulang
    // setiap frame dan menghasilkan draw list baru setiap kali.
    for frame in 1..=3 {
        gui.begin_frame(Input::default());

        gui.window("Widget Dasar")
            .size(foxgui::Vec2::new(420.0, 340.0))
            .show(|gui| {
                gui.label("Halo dari FoxGui!");
                gui.separator();

                gui.horizontal(|gui| {
                    if gui.button("Tambah").clicked() {
                        clicks += 1;
                    }
                    if gui.button("Reset##reset_clicks").clicked() {
                        clicks = 0;
                    }
                    gui.label(&format!("klik: {clicks}"));
                });

                gui.checkbox("Aktif", &mut enabled);
                if gui.slider("Volume", &mut volume, 0.0..=1.0).changed() {
                    println!("volume berubah menjadi {volume:.2}");
                }
                gui.slider_int("Jumlah", &mut count, 0..=10);
                gui.text_input("Nama", &mut name);

                gui.separator();
                gui.label(&format!(
                    "aktif={enabled} volume={volume:.2} jumlah={count} nama={name:?}"
                ));
            });

        let draw_data = gui.end_frame();
        println!(
            "frame {frame}: {} draw command ({})",
            draw_data.len(),
            draw_data.draw_list.summary()
        );
    }

    println!("\nState akhir aplikasi:");
    println!("  enabled = {enabled}");
    println!("  volume  = {volume:.2}");
    println!("  count   = {count}");
    println!("  name    = {name:?}");
    println!("  clicks  = {clicks}");
}
