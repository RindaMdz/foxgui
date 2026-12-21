# Changelog

Semua perubahan penting FoxGui dicatat di file ini.
Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/),
dan project ini memakai [Semantic Versioning](https://semver.org/lang/id/).

## [Unreleased]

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

### Ditambahkan

- `Rect::intersection` untuk irisan dua rect (dasar clipping bersarang).

### Direncanakan

- Backend rendering wgpu dan integrasi platform winit.
- Font atlas dan pengukuran teks dari metrik font sebenarnya.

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
