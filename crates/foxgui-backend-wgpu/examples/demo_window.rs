//! Demo window FoxGui sungguhan: backend wgpu + winit.
//!
//! Jalankan:
//! `cargo run -p foxgui-backend-wgpu --example demo_window`
//!
//! Yang dapat dicoba (Tahap 4): seret title bar untuk memindah,
//! klik chevron kanan title bar atau klik ganda title bar untuk
//! collapse, seret tepi kanan/bawah/sudut untuk resize, dan gulir
//! konten panjang window pertama dengan roda mouse atau scrollbar.
//! Klik label checkbox untuk men-toggle, label input teks untuk
//! fokus, dan label slider hanya memberi fokus (seret track-nya
//! untuk mengubah nilai).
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
            // initial_*: sesudah frame pertama posisi dan ukuran
            // dimiliki pengguna (dapat diseret/di-resize persisten).
            gui.window("Demo FoxGui")
                .initial_position(Vec2::new(40.0, 40.0))
                .initial_size(Vec2::new(460.0, 360.0))
                .show(|gui| {
                    gui.label("Halo dari FoxGui! Seret title bar untuk memindah.");
                    gui.label("Chevron kanan / klik ganda title: collapse.");
                    gui.label("Seret tepi kanan, bawah, atau sudut: resize.");
                    gui.separator();

                    if gui.button("Klik saya").clicked() {
                        clicks += 1;
                    }
                    gui.label(&format!("Tombol diklik {clicks} kali"));

                    gui.checkbox("Aktif (klik labelnya juga bisa)", &mut enabled);
                    gui.slider("Volume", &mut volume, 0.0..=1.0);
                    gui.slider_int("Jumlah", &mut count, 0..=10);
                    gui.text_input("Nama", &mut name);
                    gui.label(&format!(
                        "Aktif: {enabled}, volume: {volume:.2}, jumlah: {count}, nama: {name}"
                    ));
                    gui.separator();

                    // Konten panjang agar scrollbar tampil dan scroll
                    // ter-clamp ke batas konten.
                    gui.label("Konten panjang untuk scrollbar:");
                    for i in 1..=30 {
                        gui.label(&format!("Baris konten {i}"));
                    }
                });

            gui.window("Window Kedua")
                .initial_position(Vec2::new(560.0, 80.0))
                .initial_size(Vec2::new(300.0, 180.0))
                .show(|gui| {
                    gui.label("Seret window ini menutupi window pertama:");
                    gui.label("klik dan scroll hanya diterima window teratas.");
                    gui.label("Window ini juga bisa di-collapse dan di-resize.");
                    if gui.button("Tombol window kedua").clicked() {
                        clicks += 100;
                    }
                });
        },
    );
}
