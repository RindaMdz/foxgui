//! Contoh paling sederhana: satu window, satu label, satu tombol.
//!
//! Belum ada backend renderer, jadi contoh ini berjalan *headless*:
//! ia membangun satu frame lalu mencetak draw command yang dihasilkan.
//! Backend nyata akan menggambar perintah-perintah ini ke layar.
//!
//! Jalankan: `cargo run --example hello_world`

use foxgui::{FoxGui, Input};

fn main() {
    let mut gui = FoxGui::new();
    let mut enabled = true;

    // Input kosong: dalam aplikasi nyata, backend platform (mis. winit)
    // mengisi posisi mouse, tombol, dan ukuran window setiap frame.
    gui.begin_frame(Input::default());

    if gui.window("Demo Window").begin() {
        gui.label("Hello from FoxGui!");

        if gui.button("Click Me").clicked() {
            println!("Button clicked");
        }

        gui.checkbox("Enabled", &mut enabled);

        gui.window_end();
    }

    let draw_data = gui.end_frame();

    println!("FoxGui hello_world (headless)");
    println!("  ukuran area gambar : {:?}", draw_data.window_size);
    println!("  jumlah draw command: {}", draw_data.len());
    println!("  ringkasan          : {}", draw_data.draw_list.summary());
    println!("  checkbox enabled   : {enabled}");
    println!("\nDraw command frame ini:");
    for (index, command) in draw_data.commands().iter().enumerate() {
        println!("  {index:>2}. {command:?}");
    }
}
