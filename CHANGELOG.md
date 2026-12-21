# Changelog

Semua perubahan penting FoxGui dicatat di file ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
dan project ini memakai [Semantic Versioning](https://semver.org/lang/id/).

## [Unreleased]

### Ditambahkan

- **Metrik teks asli + font atlas glyphon** (Tahap 3):
  `CosmicTextMeasurer` di backend wgpu berbagi satu `FontSystem`
  cosmic-text yang sama dengan renderer glyphon dan membentuk
  buffer shaping lewat helper yang sama, jadi lebar yang diukur
  layout core sama dengan lebar yang digambar; tinggi kotak baris
  `font_size * 1.2` di kedua sisi, hasil ukur di-cache per
  teks+ukuran (batas 512 entri). Runner memasangnya otomatis
  sebelum frame pertama; keluarga font dipilih lewat
  `AppConfig::font_family` (preferensi, fallback font cosmic-text
  bila tidak terpasang). Tanpa font sistem, pengukuran jatuh ke
  aproksimasi core dan tidak panic; tidak ada font bundel.
  `SharedFontSystem`, `FontConfig`, dan `LINE_HEIGHT_SCALE`
  diekspor backend; `WgpuRenderer::with_text`/`text_measurer`
  untuk pemakaian di luar runner.
- **Backend wgpu + winit** (`crates/foxgui-backend-wgpu`, Tahap 2):
  runner window + frame loop, penerjemahan event winit menjadi
  `Input` (koordinat fisik dibagi skala DPI, scroll, keyboard, teks),
  dan renderer wgpu untuk `DrawData` sesuai
  `docs/backend-contract.md` — rect membulat + border dalam, circle,
  line butt-cap, clip scissor efektif, painter's order persis, warna
  linear untuk target sRGB. Teks digambar glyphon (font sistem).
  Demo interaktif: `cargo run -p foxgui-backend-wgpu --example demo_window`.
- **Migrasi Cargo workspace**: core pindah utuh ke `crates/foxgui`
  (API tidak berubah, tetap nol dependensi), versi dependensi bersama
  di `workspace.dependencies` (wgpu 30 — dipilih karena glyphon 0.12
  bergantung padanya — winit 0.30, glyphon 0.12).

- **Kontrak backend tertulis** di `docs/backend-contract.md` (Tahap 1,
  menindaklanjuti S7/D5 review arsitektur): koordinat piksel logis
  asal kiri-atas, pembagian kerja DPI, ruang warna sRGB dengan alpha
  lurus, semantik border/rounding/line/teks/clip, urutan gambar, dan
  aturan evolusi API.
- `Input::pixels_per_point` (default `1.0`, disanitasi core) dan
  `DrawData::pixels_per_point`: backend mengonversi event fisik ke
  logis, core tidak mengalikan geometri apa pun, renderer mengalikan
  geometri logis menjadi fisik tepat satu kali.
- Trait `TextMeasurer` + `ApproxTextMeasurer` (modul `text`):
  backend font memasang metrik sebenarnya lewat
  `FoxGui::set_text_measurer` (closure juga diterima) dan seluruh
  widget memakainya; aproksimasi bawaan tetap menjadi default.
  `FoxGui::measure_text_at` untuk pengukuran pada ukuran tertentu.
- `Color::to_linear_f32_array` untuk pipeline linear; dokumentasi
  `Color` kini menegaskan sRGB + alpha lurus.

### Diubah

- `AppConfig` mendapat field `font_family: Option<String>` (bawaan
  `None` = sans-serif sistem); konstruksi dengan `..Default::default()`
  tidak berubah. Pemusatan vertikal teks `text_input` dan judul
  window kini memakai tinggi kotak baris hasil pengukuran, bukan
  `font_size`, agar konsisten dengan measurer font asli.
- `DrawCommand`, `Key`, dan `MouseButton` kini `#[non_exhaustive]`:
  kode yang `match` enum ini wajib lengan wildcard `_` (backend
  mengabaikan varian yang belum dikenalnya).
- `Input`, `DrawData`, dan `DrawSummary` kini `#[non_exhaustive]`:
  `Input` dikonstruksi dari `Input::default()`/`Input::new(...)` lalu
  field-nya diubah, bukan struct literal. Ini memungkinkan field baru
  ditambahkan tanpa breaking change berikutnya.
- **Guard lifecycle ditegakkan di semua build** (S1/D1): widget di
  luar frame, `begin_frame` ganda, `end_frame` tanpa `begin_frame`,
  `window_end` tanpa window terbuka, dan `pop_id`/layout yang tidak
  seimbang kini panic dengan pesan jelas, bukan hanya `debug_assert`.
  `WindowBuilder`, `Button`, dan `Label` kini `#[must_use]`, dan
  kontrak `begin() == false` didefinisikan (tidak ada yang didorong,
  `window_end` tidak boleh dipanggil).

### Diperbaiki

- Empat temuan kritis review arsitektur/API
  (`docs/review-arsitektur-api.md`), masing-masing dengan test regresi
  di `tests/critical_regressions.rs`:
  - **K1** — State `active`/`focused` tidak lagi macet bila widget
    hilang dari frame berikutnya (UI kondisional); pembersihan berbasis
    last-seen frame di `end_frame`, sekalian garbage-collection state
    window/kursor teks setelah 3600 frame tidak terlihat.
  - **K2** — Model oklusi/z-order window: window teratas di bawah mouse
    memenangkan klik dan scroll (gating susunan window frame
    sebelumnya), widget di bawah window terhalang, dan
    `wants_mouse_input()` benar di atas badan window.
  - **K3** — Clip bersarang kini di-intersect; `PushClip` menerbitkan
    clip efektif dan semantiknya untuk backend didefinisikan eksplisit,
    pasangan push/pop selalu seimbang.
  - **K4** — Slider tidak panic pada range terbalik/NaN/inf dan tidak
    menghasilkan draw command NaN (semantik sanitasi didokumentasikan);
    `slider_int` memakai aritmetika integer/`f64` sehingga nilai di
    atas 2^24 tidak berubah diam-diam tanpa interaksi.

### Ditambahkan (perbaikan kritis)

- `Rect::intersection` untuk irisan dua rect (dasar clipping bersarang).

### Direncanakan

- Seleksi teks/clipboard/IME, collapse & resize window, dan
  invalidasi redraw on-demand.

## [0.1.0] - 2026-12-21

Rilis MVP pertama.

### Ditambahkan

- Core immediate-mode GUI satu crate, tanpa dependensi eksternal,
  tanpa `unsafe`, tanpa global state.
- Frame lifecycle `begin_frame` / `end_frame` dengan output `DrawData`.
- Input platform-agnostic: mouse, keyboard, teks, scroll, delta time,
  ukuran window.
- Widget: label, button, checkbox, slider, slider_int, text_input,
  separator, window (title bar dapat diseret, clipping, scroll).
- Layout vertikal/horizontal berbasis kursor, spacing, dan padding.
- Sistem ID dengan hash deterministik, ID stack, dan pemisah `##`.
- Style: warna RGBA, ukuran font, spacing, rounding, border.
- Draw command: rect membulat + border, lingkaran, garis, teks, clipping.
- Trait `Widget` untuk widget kustom lewat `gui.add(...)`.
- Contoh headless: `hello_world`, `basic_widgets`, `demo`.
- Unit test, integration test simulasi frame, dan doctest.
