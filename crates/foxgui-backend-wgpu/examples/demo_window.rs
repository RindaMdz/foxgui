//! Demo window FoxGui sungguhan: backend wgpu + winit.
//!
//! Jalankan:
//! `cargo run -p foxgui-backend-wgpu --example demo_window`
//!
//! Untuk smoke test headless (mis. di bawah Xvfb), set
//! `FOXGUI_DEMO_FRAMES=30` agar demo berhenti sendiri setelah
//! 30 frame tergambar.

use foxgui::Vec2;
use foxgui_backend_wgpu::{run, AppConfig};

fn main() {
    let max_frames = std::env::var("FOXGUI_DEMO_FRAMES")
        .ok()
        .and_then(|value| value.parse::<u64>().ok());

    let mut clicks = 0u32;
    let mut enabled = true;
    let mut volume = 0.5f32;
    let mut count = 3i32;
    let mut name = String::from("FoxGui");

    run(
        AppConfig {
            title: "FoxGui — Demo Window".to_string(),
            max_frames,
            ..AppConfig::default()
        },
        move |gui| {
            gui.window("Demo FoxGui")
                .position(Vec2::new(40.0, 40.0))
                .size(Vec2::new(460.0, 360.0))
                .show(|gui| {
                    gui.label("Halo dari FoxGui! Window ini bisa diseret.");
                    gui.separator();

                    if gui.button("Klik saya").clicked() {
                        clicks += 1;
                    }
                    gui.label(&format!("Tombol diklik {clicks} kali"));

                    gui.checkbox("Aktif", &mut enabled);
                    gui.slider("Volume", &mut volume, 0.0..=1.0);
                    gui.slider_int("Jumlah", &mut count, 0..=10);
                    gui.text_input("Nama", &mut name);
                    gui.label(&format!(
                        "Aktif: {enabled}, volume: {volume:.2}, jumlah: {count}, nama: {name}"
                    ));
                });

            gui.window("Window Kedua")
                .position(Vec2::new(560.0, 80.0))
                .size(Vec2::new(300.0, 180.0))
                .show(|gui| {
                    gui.label("Seret window ini menutupi window pertama:");
                    gui.label("klik dan scroll hanya diterima window teratas.");
                    if gui.button("Tombol window kedua").clicked() {
                        clicks += 100;
                    }
                });
        },
    );
}
