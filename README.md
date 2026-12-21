# FoxGui

Library GUI *immediate-mode* yang bersih, modular, dan ramah manusia untuk
Rust — terinspirasi oleh konsep immediate-mode GUI secara umum, dengan
desain API orisinal FoxGui.

> **Status: MVP (v0.1.0).** Core GUI sudah berfungsi penuh dan teruji,
> tetapi belum ada backend renderer/platform. Output core adalah
> *draw list* yang siap digambar backend pilihan Anda; contoh-contoh di
> repository ini berjalan headless dan mencetak draw command-nya.

## Ide dasar

Tidak ada pohon widget yang disimpan library. Setiap frame, aplikasi
mendeskripsikan ulang UI-nya dan langsung bereaksi terhadap hasil
interaksi widget. Nilai widget (bool, angka, string) tetap dimiliki
aplikasi Anda.

```rust
use foxgui::{FoxGui, Input};

let mut gui = FoxGui::new();
let mut enabled = true;

// `input` biasanya datang dari backend platform (winit, SDL, ...).
// Di sini kita memakai input kosong agar contoh dapat berjalan headless.
let input = Input::default();
gui.begin_frame(input);

if gui.window("Demo Window").begin() {
    gui.label("Hello from FoxGui!");

    if gui.button("Click Me").clicked() {
        println!("Button clicked");
    }

    gui.checkbox("Enabled", &mut enabled);

    gui.window_end();
}

// Draw list diserahkan ke backend renderer pilihan Anda.
let draw_data = gui.end_frame();
assert!(!draw_data.is_empty());
```

Contoh di atas identik dengan doctest di `src/lib.rs`, sehingga selalu
terverifikasi dapat dikompilasi dan dijalankan oleh `cargo test`.

## Fitur MVP

- **Frame lifecycle** — `begin_frame(input)` → bangun UI → `end_frame()`
  menghasilkan `DrawData`.
- **Input dasar** — posisi mouse, tombol mouse (ditekan/dilepas/ditahan),
  keyboard, teks yang diketik, scroll, delta time, ukuran window.
  Diterjemahkan backend platform ke struct `Input`; core tidak bergantung
  pada winit/SDL/dll.
- **Widget** — `label`, `button`, `checkbox`, `slider` (+ `slider_int`),
  `text_input` (fokus klik, ketik, Backspace/Delete, kursor, Home/End),
  `separator`, dan `window` (title bar dapat diseret, latar, clipping
  konten, scroll roda mouse).
- **Layout** — vertikal secara bawaan, `gui.horizontal(|gui| { ... })`
  untuk berdampingan, spacing, padding, dan posisi kursor yang dapat
  diatur manual.
- **Sistem ID** — hash deterministik dari label + ID stack
  (`push_id`/`pop_id`), termasuk pemisah `##` untuk membedakan teks
  tampilan dari identitas: `"Simpan##a"` dan `"Simpan##b"` tampil sama
  tetapi widget berbeda.
- **State internal** — widget hover/aktif/fokus, posisi kursor teks, dan
  posisi window, semuanya per-instance `FoxGui` (tanpa global state).
  Widget aktif/fokus yang hilang dari frame berikutnya (UI kondisional)
  dibersihkan otomatis, dan state persisten widget/window yang lama
  tidak terlihat dibuang agar tidak membocorkan memori.
- **Oklusi window** — window teratas di bawah mouse memenangkan klik dan
  scroll; klik di badan window tidak tembus ke aplikasi
  (`wants_mouse_input()`), dan widget di bawah window tidak menerima
  interaksi. Gating memakai susunan window frame sebelumnya, jadi ada
  jeda satu frame untuk window yang baru muncul/berpindah.
- **Draw command** — rect (termasuk sudut membulat dan border), lingkaran,
  garis, teks, dan clipping (`PushClip`/`PopClip`) dalam urutan gambar.
  `PushClip` membawa clip efektif yang sudah di-intersect core dengan
  clip induknya, sama dengan yang dipakai hit-test.
- **Style** — warna RGBA, ukuran font, spacing, padding, rounding, border;
  dapat diubah kapan saja lewat `gui.style_mut()`.
- **Response** — setiap widget mengembalikan `Response` dengan
  `clicked()`, `hovered()`, `changed()`, `focused()`, dan `rect()`.

## Prinsip desain

- KISS dan separation of concerns: data UI, input, layout, draw command,
  dan rendering dipisah tegas.
- Core **tanpa dependensi eksternal sama sekali**, tanpa `unsafe`
  (`#![forbid(unsafe_code)]`), dan tanpa global state.
- API publik seminimal mungkin tetapi ekspresif, idiomatis Rust
  (ownership dan borrowing, builder yang dikonsumsi, closure layout).
- Readability di atas optimasi prematur.

## Struktur repository

FoxGui dimulai sebagai **satu crate** dengan modul-modul yang rapi,
bukan banyak crate kosong. Batas modulnya sudah mengikuti batas crate
masa depan (core / types / backend), sehingga migrasi ke Cargo workspace
nanti bersifat mekanis. Alasan lengkapnya ada di
[`docs/architecture.md`](docs/architecture.md).

```text
foxgui/
├── Cargo.toml
├── README.md
├── LICENSE
├── CONTRIBUTING.md
├── CHANGELOG.md
├── CODE_OF_CONDUCT.md
├── docs/
│   ├── architecture.md
│   ├── backend-contract.md # kontrak persis untuk penulis backend
│   └── review-arsitektur-api.md
├── examples/
│   ├── hello_world.rs      # satu window, label, tombol (headless)
│   ├── basic_widgets.rs    # semua widget dasar
│   └── demo.rs             # simulasi klik/drag/mengetik frame demi frame
├── src/
│   ├── lib.rs
│   ├── context.rs          # FoxGui: lifecycle frame, ID/layout/clip stack
│   ├── input.rs            # Input dari backend platform
│   ├── id.rs               # identitas widget + pemisah ##
│   ├── layout.rs           # mesin layout berbasis kursor
│   ├── style.rs            # warna & parameter gaya
│   ├── text.rs             # trait TextMeasurer (metrik font backend)
│   ├── state.rs            # state interaksi antar-frame
│   ├── response.rs         # hasil interaksi widget
│   ├── draw.rs             # draw command & draw list
│   ├── geometry.rs         # Vec2 & Rect
│   ├── widget.rs           # trait Widget untuk widget kustom
│   └── widgets/
│       ├── label.rs  button.rs  checkbox.rs  slider.rs
│       └── text_edit.rs  separator.rs  window.rs
└── tests/                  # integration test simulasi frame
```

## Mencoba

Membutuhkan Rust stable (MSRV 1.70).

```bash
cargo run --example hello_world
cargo run --example basic_widgets
cargo run --example demo
cargo test
```

## Keterbatasan MVP & langkah berikutnya

- **Belum ada backend.** Langkah berikutnya: crate backend
  `foxgui-backend-wgpu` + integrasi winit yang menerjemahkan event ke
  `Input` dan menggambar `DrawData`.
- **Pengukuran teks bawaan adalah aproksimasi** deterministik berbasis
  ukuran font, placeholder sampai backend memasang metrik font
  sebenarnya lewat trait `TextMeasurer`
  (`gui.set_text_measurer(...)`); seluruh widget sudah memakainya.
- **Kontrak backend sudah dikunci** (koordinat/DPI, warna sRGB,
  semantik draw command, guard lifecycle) di
  [`docs/backend-contract.md`](docs/backend-contract.md), siap diuji
  prototipe backend wgpu + winit berikutnya.
- Input teks satu baris tanpa seleksi, clipboard, atau IME.
- Belum ada: collapse/close window, resize window, menu, tabel, docking,
  multi-line text, dan aksesibilitas.

## Berkontribusi

Lihat [CONTRIBUTING.md](CONTRIBUTING.md). Semua kontributor diharapkan
mengikuti [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## Lisensi

MIT — lihat [LICENSE](LICENSE).
