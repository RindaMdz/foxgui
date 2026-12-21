# FoxGui

[English](README.md) | **Bahasa Indonesia**

Library GUI *immediate-mode* yang bersih, modular, dan ramah manusia untuk
Rust — terinspirasi oleh konsep immediate-mode GUI secara umum, dengan
desain API orisinal FoxGui.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![MSRV](https://img.shields.io/badge/MSRV-core%201.70%20%7C%20backend%201.87-orange.svg)

> **Status: MVP + prototipe backend (v0.2.0).** Core GUI berfungsi
> penuh dan teruji, dan backend resmi pertama
> (`foxgui-backend-wgpu`, wgpu + winit) sudah dapat membuka window
> sungguhan dengan widget interaktif. Core tetap terpisah total dari
> backend: outputnya *draw list* yang dapat digambar backend pilihan
> Anda, dan contoh headless-nya mencetak draw command.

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

// Gaya closure `show(...)` adalah gaya window utama FoxGui:
// tidak mungkin lupa menutup window.
gui.window("Demo Window").show(|gui| {
    gui.label("Hello from FoxGui!");

    if gui.button("Click Me").clicked() {
        println!("Button clicked");
    }

    gui.checkbox("Enabled", &mut enabled);
});

// Draw list diserahkan ke backend renderer pilihan Anda.
let draw_data = gui.end_frame();
assert!(!draw_data.is_empty());
```

Contoh di atas identik dengan doctest utama di `crates/foxgui/src/lib.rs`,
sehingga selalu terverifikasi dapat dikompilasi dan dijalankan oleh
`cargo test`. Pasangan `begin()`/`window_end()` tetap didukung penuh
sebagai gaya alternatif untuk alur kontrol yang tidak cocok dengan
closure, dan juga menjadi doctest di file yang sama.

## Fitur MVP

- **Frame lifecycle** — `begin_frame(input)` → bangun UI → `end_frame()`
  menghasilkan `DrawData`.
- **Input dasar** — posisi mouse, tombol mouse (ditekan/dilepas/ditahan),
  keyboard, teks yang diketik, scroll, delta time, ukuran window.
  Diterjemahkan backend platform ke struct `Input`; core tidak bergantung
  pada winit/SDL/dll.
- **Widget** — `label`, `button`, `checkbox`, `slider` (+ `slider_int`),
  `text_input` (fokus klik, ketik, Backspace/Delete, kursor, Home/End),
  `separator`, dan `window` (title bar dapat diseret, collapse lewat
  chevron/klik ganda, resize tepi/sudut, clipping konten, scrollbar
  vertikal + scroll roda mouse ter-clamp ke batas konten). Klik label
  checkbox men-toggle, klik label `text_input` memberi fokus, dan klik
  label slider hanya memberi fokus — nilai hanya berubah bila seretan
  dimulai di track.
- **Layout** — vertikal secara bawaan, `gui.horizontal(|gui| { ... })`
  untuk berdampingan, spacing, padding, dan posisi kursor yang dapat
  diatur manual.
- **Sistem ID** — hash deterministik dari label + ID stack
  (`push_id`/`pop_id`), termasuk pemisah `##` untuk membedakan teks
  tampilan dari identitas: `"Simpan##a"` dan `"Simpan##b"` tampil sama
  tetapi widget berbeda. Dua widget interaktif dengan Id yang sama
  dalam satu frame panic dengan pesan yang menyebut labelnya,
  bukan diam-diam berbagi state; label yang sama di scope berbeda
  tidak masalah.
- **State internal** — widget hover/aktif/fokus, posisi kursor teks, dan
  posisi window, semuanya per-instance `FoxGui` (tanpa global state).
  Hanya `text_input` dan slider yang mengambil fokus keyboard; klik
  di tempat lain melepasnya, jadi `wants_keyboard_input()` hanya
  `true` selama pengonsumsi keyboard terfokus. Widget aktif/fokus
  yang hilang dari frame berikutnya (UI kondisional) dibersihkan
  otomatis, state persisten konten di dalam window collapsed
  dipertahankan selama terus dibangun, dan state widget/window
  yang lama tidak terlihat dibuang agar tidak membocorkan memori.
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
- **Kebenaran input** — karakter AltGr (Ctrl+Alt) adalah teks
  ketikan, bukan shortcut; key repeat yang ter-batch dalam satu
  frame semuanya berlaku; nilai input tidak berhingga disanitasi
  di `begin_frame` sehingga NaN/inf tidak pernah mencapai draw
  command; scope `push_id`/layout yang tidak seimbang panic,
  bukan bocor; dan widget di dalam window collapsed tidak pernah
  mengubah nilai aplikasi.

## Prinsip desain

- KISS dan separation of concerns: data UI, input, layout, draw command,
  dan rendering dipisah tegas.
- Core **tanpa dependensi eksternal sama sekali**, tanpa `unsafe`
  (`#![forbid(unsafe_code)]`), dan tanpa global state.
- API publik seminimal mungkin tetapi ekspresif, idiomatis Rust
  (ownership dan borrowing, builder yang dikonsumsi, closure layout).
- Readability di atas optimasi prematur.

## Struktur repository

FoxGui adalah Cargo workspace dengan dua crate:

- **`crates/foxgui`** — core: layout, interaksi, state, draw list.
  **Nol dependensi eksternal**, tanpa `unsafe`, tanpa global state.
- **`crates/foxgui-backend-wgpu`** — backend resmi pertama: renderer
  wgpu untuk `DrawData` (bentuk + teks glyphon/font sistem) dan
  integrasi winit yang menerjemahkan event menjadi `Input`, mengikuti
  kontrak persis di
  [`docs/backend-contract.md`](docs/backend-contract.md).

```text
foxgui/
├── Cargo.toml              # workspace (versi dependensi bersama)
├── README.md  LICENSE  CONTRIBUTING.md  CHANGELOG.md
├── docs/
│   ├── architecture.md
│   └── backend-contract.md # kontrak persis untuk penulis backend
└── crates/
    ├── foxgui/             # core, nol dependensi
    │   ├── src/            # context, input, layout, draw, widgets, ...
    │   ├── examples/       # contoh headless (hello_world, demo, ...)
    │   └── tests/          # integration test simulasi frame
    └── foxgui-backend-wgpu/
        ├── src/            # app, platform, renderer, text (measurer asli)
        └── examples/
            └── demo_window.rs  # window sungguhan, widget interaktif
```

Alasan keputusan arsitekturnya ada di
[`docs/architecture.md`](docs/architecture.md).

## Mencoba

Membutuhkan Rust stable. Core saja MSRV 1.70; backend wgpu
membutuhkan Rust >= 1.87 (syarat wgpu 30).

Demo window sungguhan (wgpu + winit):

```bash
cargo run -p foxgui-backend-wgpu --example demo_window
```

Contoh headless core (tanpa window/GPU) dan test:

```bash
cargo run -p foxgui --example hello_world
cargo run -p foxgui --example basic_widgets
cargo run -p foxgui --example demo
cargo test --workspace
```

## Keterbatasan MVP & langkah berikutnya

- **Backend masih prototipe.** Satu window, redraw berkelanjutan
  dibatasi vsync selama window terlihat, tanpa MSAA. Frame yang
  tidak bisa dipresentasikan dilewati dengan backoff dan tidak
  mengonsumsi input; kegagalan startup/fatal dilaporkan `try_run`
  sebagai `BackendError`.
- **Teks memakai metrik font asli.** Backend wgpu
  menggambar teks dengan glyphon/cosmic-text (font sistem, atlas
  internal glyphon) dan runner otomatis memasang
  `CosmicTextMeasurer` yang berbagi satu `FontSystem` yang sama
  dengan renderer, jadi lebar yang diukur layout sama dengan lebar
  yang digambar; hasil ukur di-cache per teks+ukuran. Keluarga font
  dapat dipilih lewat `AppConfig::font_family`. Bila mesin tidak
  punya font sistem, pengukuran jatuh ke aproksimasi deterministik
  core (`ApproxTextMeasurer`, tetap bawaan core tanpa backend) dan
  teks mungkin tidak tergambar — tidak ada font yang dibundel.
- **Kontrak backend sudah dikunci** (koordinat/DPI, warna sRGB,
  semantik draw command, guard lifecycle, pengukuran teks) di
  [`docs/backend-contract.md`](docs/backend-contract.md) dan
  diimplementasikan backend wgpu + winit.
- Input teks satu baris dengan seleksi (Shift+panah, drag,
  klik ganda kata, Ctrl/Cmd+A), tetapi belum ada clipboard/IME. Kursor
  bergerak dan menghapus per grapheme cluster (aksen gabungan, emoji
  ZWJ, bendera, skin tone, keycap, CRLF) memakai segmentasi praktis
  buatan sendiri di core — subset UAX #29, bukan implementasi penuh,
  agar core tetap tanpa dependensi.
- Belum ada: close window, menu, tabel, docking, multi-line text, dan
  aksesibilitas.

## Versi & stabilitas

FoxGui mengikuti [Semantic Versioning](https://semver.org/). Kedua
crate berbagi satu versi dan dirilis bersama. Selama versi di
bawah 1.0, API masih dapat berkembang:

- **Breaking change** (item publik dihapus/diganti nama, tanda
  tangan atau semantik berubah, field baru pada struct exhaustive
  seperti `Style`/`Colors`) hanya masuk rilis **minor**
  (0.2 → 0.3) dan dicatat di [CHANGELOG.md](CHANGELOG.md). Rilis
  patch (0.2.0 → 0.2.1) tidak pernah mematahkan API publik.
- Tipe bertanda `#[non_exhaustive]` (enum input/draw, `Input`,
  `DrawData`, `Modifiers`, `AppConfig`/`FontConfig` backend,
  `BackendError`, ...) dapat bertambah varian atau field di rilis
  mana pun; konstruksi lewat `Default`/konstruktor/builder dan
  match enum dengan wildcard.
- **Dependensi publik:** tipe `wgpu` dan `winit` muncul di API
  publik backend, jadi backend me-re-export versi persis yang
  dipakainya sebagai `foxgui_backend_wgpu::wgpu` dan
  `foxgui_backend_wgpu::winit` — pakai itu, jangan deklarasikan
  dependensi sendiri. Menaikkan salah satunya ke versi major baru
  adalah breaking change (rilis minor sebelum 1.0). Crate core
  tidak punya dependensi sama sekali.
- **MSRV:** core 1.70, backend 1.87. Menaikkan MSRV diperlakukan
  sebagai breaking change (rilis minor sebelum 1.0) dan dicatat di
  changelog; tidak pernah naik di rilis patch.

API publik hidup di root tiap crate (plus `foxgui::prelude` untuk
tipe aplikasi yang umum); modul implementasi bersifat
crate-private.

## Berkontribusi

Lihat [CONTRIBUTING.md](CONTRIBUTING.md). Semua kontributor diharapkan
mengikuti [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## Lisensi

MIT — lihat [LICENSE](LICENSE).
