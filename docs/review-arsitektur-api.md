# Review Arsitektur & API FoxGui

Review kritis terhadap kode aktual di repository ini, dilakukan sebelum
backend wgpu/winit dibangun. Review ini **tidak mengubah kode atau API**;
isinya adalah temuan, opsi, dan rekomendasi. Keputusan yang berdampak
pada bentuk API ditandai jelas sebagai **menunggu keputusan Rinda**.

Cara kerja yang dipakai (nalar-adaptif): tujuan dan syarat sukses yang
bisa diperiksa dirumuskan di awal, fakta dipisahkan dari asumsi, opsi
dibandingkan sebelum keputusan besar, batas izin dijaga (review saja),
dan setiap temuan perilaku dibuktikan dengan membaca kode serta probe
test sementara di luar repository (tidak ditinggalkan di repo).

## Status perbaikan (2026-12-21)

Rinda menyetujui rekomendasi dokumen ini untuk temuan kritis
("Perbaiki temuan kritisnya dulu"). Keempatnya **sudah diperbaiki pada
2026-12-21**, masing-masing dengan test regresi di
`tests/critical_regressions.rs` yang gagal sebelum perbaikan dan lulus
sesudahnya:

- **K1 — diperbaiki.** Pembersihan `active`/`focused` berbasis
  last-seen frame di `end_frame`; state window/kursor teks di-GC setelah
  3600 frame tidak terlihat.
- **K2 — diperbaiki**, dengan keputusan **D3 opsi C** yang diambil
  sesuai rekomendasi: gating oklusi window berbasis susunan rect window
  frame sebelumnya, first-wins untuk widget lepas yang saling tumpang
  tindih, `wants_mouse_input` mencakup badan window.
- **K3 — diperbaiki.** Clip di-intersect; `PushClip` menerbitkan clip
  efektif dan kontraknya untuk backend ditulis eksplisit di modul
  `draw`; pasangan push/pop selalu seimbang.
- **K4 — diperbaiki**, dengan semantik slider tidak valid yang diambil
  sesuai rekomendasi: range terbalik ditukar, nilai `NaN` menjadi batas
  bawah, batas `NaN` diganti batas lainnya, batas tak hingga di-clamp
  ke `±f32::MAX`, dan `slider_int` dihitung dengan aritmetika
  integer/`f64`.

Keputusan lain yang **masih menunggu Rinda** dan tidak diubah oleh
perbaikan ini: D2 (gaya window utama), D8 (bahasa dokumentasi), seberapa
keras guard lifecycle di release (D1), dan grapheme/Unicode (S3/D4).
Temuan sedang/rendah di bawah juga belum disentuh, kecuali yang
terselesaikan sebagai efek samping K1–K4 (GC state pada S4 dan
semantik `wants_*` pada S10 sebagian).

## Status Tahap 1: kontrak backend + guard lifecycle (2026-12-21)

Rinda menyetujui Tahap 1. Temuan **S1 dan S7 selesai** pada
2026-12-21, mengikuti rekomendasi D1 (opsi A), D4 (opsi A), dan D5
(opsi A/C) dokumen ini:

- **S1 — selesai.** Guard lifecycle kini `assert!` di semua build
  (widget di luar frame, `begin_frame` ganda, `end_frame` tanpa
  `begin_frame`, `window_end` tanpa window terbuka, `pop_id`/layout
  tak seimbang atau arah tak berpasangan panic dengan pesan jelas);
  `WindowBuilder`, `Button`, `Label` adalah `#[must_use]`; kontrak
  `begin() == false` didefinisikan (tidak ada yang didorong,
  `window_end` tidak boleh dipanggil) dan pola contoh resmi tetap
  benar. Doc comment `end_frame` yang dulu tidak sesuai kode sudah
  diluruskan pada perbaikan K1. Test: `tests/backend_contract.rs`.
- **S7 — selesai.** Kontrak backend tertulis lengkap di
  `docs/backend-contract.md`: koordinat piksel logis + DPI
  (`pixels_per_point` di `Input`/`DrawData`, disanitasi, pembagian
  kerja core vs backend eksplisit), warna sRGB alpha lurus
  (+ `Color::to_linear_f32_array`), border di dalam rect, rounding
  di-clamp, line butt cap, teks kotak baris dengan baseline milik
  backend, clip efektif (dari K3), dan `#[non_exhaustive]` pada
  `DrawCommand`/`Key`/`MouseButton`/`Input`/`DrawData`/`DrawSummary`.
  Trait `TextMeasurer` (D4) terpasang dan dipakai seluruh widget,
  dengan `ApproxTextMeasurer` sebagai default. Yang sengaja ditunda
  ke prototipe backend (tahap 2) sesuai D5: texture/image, mesh,
  identitas font — penambahannya aman lewat `#[non_exhaustive]`.

Keputusan yang masih menunggu Rinda setelah Tahap 1: D2 (gaya window
utama), D8 (bahasa dokumentasi), dan grapheme/Unicode (S3). Temuan
sedang lain (S2–S6, S8–S11) belum disentuh.

## Status Tahap 4: widget & polish (2026-12-21)

Rinda menyetujui Tahap 4. Selesai pada 2026-12-21, dengan test
integrasi baru di `crates/foxgui/tests/widget_polish.rs`:

- **S6 — selesai.** Klik label checkbox men-toggle; klik label
  `text_input` memberi fokus tanpa mengubah teks/kursor; klik label
  slider hanya memberi fokus dan tidak melompatkan nilai (nilai
  berubah hanya bila seretan dimulai di track); hover konsisten di
  seluruh rect termasuk label.
- **Collapse window — selesai.** Chevron kanan title bar dan klik
  ganda title bar; konten collapsed tidak digambar/tidak interaktif
  (`begin()` tetap `true`, `window_end()` tetap wajib), state
  persisten per Id, API programatik
  `collapsed`/`default_collapsed`/`is_window_collapsed`/
  `set_window_collapsed`, oklusi mengikuti tinggi collapsed.
- **Resize window — selesai.** Seret tepi kanan/bawah/sudut
  kanan-bawah, ukuran persisten dengan batas `MIN_WINDOW_SIZE`,
  kursor resize diminta core lewat `DrawData::mouse_cursor` dan
  diterapkan runner winit; `initial_position`/`initial_size` untuk
  nilai awal yang kemudian dimiliki pengguna.
- **Scrollbar window — selesai.** Tampil hanya saat konten melebihi
  viewport, thumb proporsional dapat diseret, klik track melompat
  halaman, scroll roda ter-clamp ke batas konten terukur, interaksi
  scrollbar menang atas widget di bawahnya, dan window tertutup
  tetap tidak menerima scroll (K2).
- **S4 — sebagian.** Cascade window berurutan dan clamp seretan
  title bar selesai (GC state sudah dari K1); window masih
  mengalokasikan ukurannya di layout induk.
- **S5 — sebagian.** Sanitasi style di `begin_frame`, kolom vertikal
  di dalam baris horizontal memakai lebar konten, horizontal kosong
  tanpa spacing, `set_cursor_pos` menyinkronkan titik awal. Belum:
  wrapping/clamp lebar widget di window sangat kecil.
- **S2 — dokumentasi.** Batasan widget kustom yang hanya dapat
  mengomposisikan widget bawaan kini tertulis eksplisit; akses
  low-level (D6) belum dibuka.
- **S8 — sebagian kecil.** `with_id`/`with_id_index` bentuk closure
  ditambahkan; penamaan, disabled state, dan permukaan API publik
  belum diubah.

Keputusan yang masih menunggu Rinda setelah Tahap 4: D2 (gaya window
utama), D8 (bahasa dokumentasi), dan grapheme/Unicode (S3). Temuan
yang masih terbuka: S3, S8 (selebihnya), S9, S10 (selebihnya), S11
(sebagian tertutup test baru), dan sisa S4/S5 di atas.

## Status keputusan D2/D8/S3 (2026-12-21)

Rinda memutuskan tiga hal yang sebelumnya menunggu, dan ketiganya
**sudah diterapkan pada 2026-12-21**:

- **D2 — diputuskan: closure gaya utama.** `gui.window("...").show(|gui| {...})`
  adalah gaya window yang diajarkan pertama di README dan doctest
  utama `crates/foxgui/src/lib.rs`; `begin()`/`window_end()` tetap
  didukung penuh sebagai alternatif terdokumentasi (doctest kedua di
  file yang sama, contoh lama tetap terkompilasi).
- **D8 — diputuskan: bilingual.** `README.md` berbahasa Inggris
  sebagai wajah utama dengan `README.id.md` pendamping Bahasa
  Indonesia (isi setara, saling menautkan); doc comment kode di
  kedua crate berbahasa Inggris; `CHANGELOG.md` dan
  `CONTRIBUTING.md` berbahasa Inggris sebagai dokumen publik;
  dokumen internal `docs/*.md` tetap Bahasa Indonesia.
- **S3 — diputuskan dan selesai: segmentasi grapheme sendiri di
  core**, tanpa dependensi baru (core tetap nol dependensi). Modul
  `crates/foxgui/src/grapheme.rs` adalah subset praktis UAX #29:
  combining marks, variation selector, skin-tone modifier, urutan
  ZWJ, pasangan regional indicator (bendera), keycap, tag, Hangul
  Jamo, dan CRLF — bukan implementasi penuh (aturan aksara kompleks
  seperti konjungsi Indic hanya diaproksimasi). Kursor `text_input`
  bergerak, menghapus (Backspace/Delete), dan ditempatkan klik mouse
  per grapheme cluster. Test: unit test di modul grapheme dan
  `crates/foxgui/tests/grapheme_text.rs`.

## Syarat sukses review ini

- [x] Batas modul, ergonomi API, kebenaran perilaku, dan kualitas
      diperiksa dari kode aktual, bukan dari laporan sebelumnya.
- [x] Temuan terurut severity dengan rujukan `file:baris`.
- [x] Temuan perilaku kunci dibuktikan dengan probe yang benar-benar
      dijalankan (15 + 4 probe), bukan sekadar dugaan.
- [x] Keputusan besar yang masih terbuka dibandingkan 2–3 opsi dengan
      kriteria yang sama, diberi rekomendasi, dan yang perlu dipilih
      pengguna ditandai sebagai menunggu keputusan.
- [x] `cargo test` dan `cargo clippy --all-targets -- -D warnings`
      dijalankan dan hasilnya dilaporkan apa adanya.
- [x] Tidak ada kode/API yang diubah; hanya dokumen ini yang ditambah.

## Ringkasan eksekutif

Fondasi FoxGui sehat untuk MVP: core benar-benar terpisah dari backend,
tanpa dependensi eksternal, tanpa `unsafe`, tanpa global state, dan API
contoh pengguna bekerja persis seperti yang dijanjikan. Itu modal yang
bagus dan tidak perlu dibongkar.

Namun ada **empat masalah yang sebaiknya diselesaikan sebelum backend
dibangun**, karena backend akan mengunci kontraknya:

1. **State aktif/fokus bisa macet selamanya** bila widget yang sedang
   ditekan/fokus hilang dari frame berikutnya (UI kondisional adalah
   pola normal immediate-mode). Setelah itu tidak ada widget lain yang
   bisa diklik.
2. **Tidak ada model oklusi/z-order**: widget yang digambar belakangan
   (di atas) kalah hit-test dari yang di bawahnya, dua window tumpang
   tindih sama-sama menerima scroll, dan badan window tidak dianggap
   "milik GUI" oleh `wants_mouse_input`.
3. **Clip tidak di-intersect dan semantik `PushClip` tidak terdefinisi**
   untuk backend: hit-test dan gambar bisa tidak sepakat tentang apa
   yang terlihat.
4. **Slider bisa panic** (range terbalik/NaN) dan nilai NaN menghasilkan
   draw command berkoordinat NaN; `slider_int` diam-diam mengubah nilai
   besar tanpa interaksi.

Selebihnya adalah utang ergonomi dan kontrak yang wajar untuk MVP,
tetapi beberapa di antaranya (semantik draw command, `#[non_exhaustive]`,
skala DPI, pengukuran teks) jauh lebih murah diputuskan sekarang
daripada setelah backend dan pengguna pertama ada.

## Fakta vs asumsi

### Fakta (dari kode dan probe yang dijalankan)

- Satu crate, ~2.600 baris `src/`, nol dependensi (`Cargo.toml:12-14`),
  `#![forbid(unsafe_code)]` dan `#![warn(missing_docs)]` (`src/lib.rs:52-53`).
- 86 fungsi `pub` di `src/`; tidak ada satu pun `#[must_use]` atau
  `#[non_exhaustive]` di seluruh crate.
- `cargo test`: 28 lulus (11 unit, 7 integration interaksi, 6
  integration layout/draw, 4 doctest). `cargo clippy --all-targets --
  -D warnings`: bersih.
- Probe membuktikan antara lain: active macet setelah widget hilang,
  window berurutan muncul di posisi cascade yang sama persis (20,20),
  dua window tumpang tindih sama-sama ter-scroll 24px, klik pada label
  slider melompatkan nilai ke maksimum (1,0), range slider terbalik
  panic, nilai NaN menghasilkan grab di koordinat NaN, tombol kedua
  dengan label identik tidak pernah bisa diklik, widget di bawah
  memenangkan klik atas widget di atasnya, dan `slider_int` mengubah
  16.777.217 menjadi 16.777.216 dengan `changed=true` tanpa interaksi.

### Asumsi (belum tentu benar; memengaruhi rekomendasi)

- Backend pertama adalah wgpu + winit, satu window OS, target ~60 fps.
- FoxGui akan dipublikasikan (GitHub dan mungkin crates.io) sehingga
  kompatibilitas API publik mulai penting sejak versi 0.x.
- Audiens ganda: pemula yang butuh API sederhana dan pengguna lanjut
  yang butuh fondasi kuat — sesuai tujuan awal project.
- Label widget umumnya stabil antar-frame (prasyarat sistem ID
  immediate-mode mana pun).

Bila asumsi ini berubah (mis. FoxGui hanya untuk pemakaian pribadi),
beberapa rekomendasi soal semver dan dokumentasi bisa dilonggarkan.

## Yang sudah kuat

- **Pemisahan core/backend nyata, bukan slogan.** Kontraknya tiga tipe
  data biasa: `Input` masuk, `Response` keluar per widget, `DrawData`
  keluar per frame. Core bisa diuji headless, dan test memang
  melakukannya.
- **State per-instance.** Semua state interaksi ada di `GuiState`
  milik `FoxGui` (`src/state.rs:23-38`); tidak ada global. Nilai widget
  tetap milik aplikasi — keputusan immediate-mode yang benar.
- **Modul internal yang memang internal.** `layout` dan `state` adalah
  `pub(crate)` (`src/lib.rs:60,62`); `Response` field-nya privat dengan
  setter `pub(crate)` (`src/response.rs:20-55`), jadi bentuknya bisa
  berevolusi.
- **Klik yang bisa dibatalkan.** Tekan-lalu-lepas-di-widget-sama
  (`src/context.rs:471-496`) adalah perilaku yang benar dan teruji,
  termasuk pembatalan saat mouse diseret keluar.
- **Kursor teks aman dari panic Unicode.** Indeks byte selalu di-clamp
  ke batas karakter (`src/widgets/text_edit.rs:131-139,189-212`);
  teks multibyte tidak akan membuat `text[..cursor]` panic. (Soal
  grapheme, lihat temuan S3.)
- **Kejujuran placeholder.** Pengukuran teks aproksimasi dan
  keterbatasan MVP didokumentasikan apa adanya di kode dan
  `docs/architecture.md`. Ini kebiasaan yang harus dipertahankan.
- **Contoh API pengguna adalah doctest** (`src/lib.rs:12-38`), jadi
  contoh di README tidak bisa diam-diam basi.

## Temuan

### Kritis — selesaikan sebelum backend mengunci kontrak

**K1. State `active`/`focused` macet bila widget hilang dari frame.** ✅ *Diperbaiki 2026-12-21.*
Pembersihan `active` hanya terjadi di dalam `interact()` milik widget
itu sendiri (`src/context.rs:487-496`). Bila widget yang sedang ditekan
tidak digambar pada frame berikutnya — pola normal untuk UI kondisional,
mis. tombol yang menutup panelnya sendiri — `active` tidak pernah
dibersihkan. Probe membuktikan: setelah itu tombol lain tidak bisa
di-hover maupun diklik, selamanya, sampai widget asal digambar lagi.
Hal yang sama berlaku untuk `focused`: field teks yang hilang membuat
`wants_keyboard_input()` tetap `true` dan ketikan hilang tanpa jejak.
Perbaikan yang lazim: catat frame terakhir setiap ID terlihat, dan di
`end_frame` bersihkan `active`/`focused` yang tidak terlihat frame ini.
Ini juga fondasi untuk garbage-collection state (lihat S4).

**K2. Tidak ada model oklusi / z-order hit-test.** ✅ *Diperbaiki 2026-12-21 (D3 opsi C).*
`interact()` memproses widget sesuai urutan panggil, dan yang pertama
menekan menjadi `active`; widget berikutnya yang tumpang tindih
kehilangan hover karena `active` sudah terisi (`src/context.rs:474`).
Probe membuktikan widget yang digambar *di bawah* memenangkan klik atas
widget yang digambar *di atasnya* — kebalikan dari urutan gambar
(painter's order di `src/draw.rs:3-7`). Konsekuensi lain yang terbukti:
dua window tumpang tindih sama-sama menerima scroll karena ceknya hanya
`rect.contains(mouse)` (`src/widgets/window.rs:163`), dan
`wants_mouse_input()` bernilai `false` saat mouse di atas badan window
(karena hanya title bar dan widget interaktif yang mengeset `hot`,
`src/context.rs:100-103`), sehingga backend akan meneruskan klik
"menembus" window ke aplikasi. Ini keputusan arsitektur, bukan bug
sepele — opsinya dibahas di D3.

**K3. Clip tidak di-intersect; semantik `PushClip` belum terdefinisi.** ✅ *Diperbaiki 2026-12-21.*
`current_clip()` hanya mengembalikan puncak stack
(`src/context.rs:433-438`), bukan irisan seluruh stack. Probe membuktikan
tombol di window dalam yang menjorok keluar dari window luar tetap bisa
di-hover/diklik pada bagian yang seharusnya ter-clip. Di sisi gambar,
`DrawCommand::PushClip` (`src/draw.rs:63-70`) tidak menyatakan apakah
backend harus meng-intersect dengan clip sebelumnya atau menggantinya —
dua backend yang sama-sama "benar" akan menggambar hasil berbeda, dan
salah satunya tidak sepakat dengan hit-test core. Kontrak ini harus
ditulis eksplisit (rekomendasi: intersect, seperti scissor stack pada
umumnya) dan `current_clip` harus menghitung irisan yang sama.
Catatan terkait: `pop_clip()` tetap mengeluarkan `PopClip` walau stack
sudah di dasar (`src/context.rs:426-431`), jadi pasangan clip bisa tidak
seimbang bila ada pemanggilan berlebih.

**K4. Slider panic dan NaN.** ✅ *Diperbaiki 2026-12-21.*
`value.clamp(min, max)` (`src/widgets/slider.rs:41`) panic di semua
build bila range terbalik (`1.0..=0.0`, terbukti) atau batasnya NaN.
Nilai `NaN` lolos dari clamp, menghasilkan rasio NaN dan `Circle` grab
di koordinat NaN (terbukti) — draw command seperti itu bisa meracuni
seluruh buffer vertex backend. `slider_int` mengonversi lewat `f32`
(`src/widgets/slider.rs:133-145`) sehingga nilai di atas 2^24 kehilangan
presisi dan *berubah sendiri* dengan `changed=true` tanpa interaksi
(terbukti: 16.777.217 → 16.777.216). Minimal: sanitasi range/nilai di
awal (tukar bila terbalik atau perlakukan sebagai kosong — perlu
keputusan semantik), ganti NaN dengan `min`, dan hitung `slider_int`
dengan aritmetika `i64`/`f64` atau dokumentasikan batas presisinya.

### Sedang — utang ergonomi/kontrak yang membesar bila ditunda

**S1. Penyalahgunaan lifecycle hanya dijaga `debug_assert`.** ✅ *Selesai pada Tahap 1 (2026-12-21); lihat status di atas.*
Widget yang dipanggil di luar frame tidak error: `ensure_layout()`
diam-diam membuat layout/id/clip stack (`src/context.rs:356-371`),
sehingga `gui.button(...)` sebelum `begin_frame` "berhasil" dan gambarnya
dibuang frame berikutnya (terbukti). `begin_frame` ganda, `pop_id` tak
seimbang, dan `end_horizontal` yang salah arah semuanya hanya
`debug_assert` (`src/context.rs:119-122,190-196,391-399`) — di release,
semuanya diam-diam mengacaukan stack. Lebih buruk, doc comment
`end_frame` mengklaim window yang lupa ditutup memicu `debug_assert`
(`src/context.rs:145-146`), padahal kodenya tidak memilikinya — dokumen
berbohong. `WindowBuilder` juga tidak `#[must_use]`, jadi
`gui.window("X");` tanpa `begin()`/`show()` tidak melakukan apa-apa
tanpa peringatan compiler. Dan kontrak `begin()` yang mengembalikan
`false` (untuk collapse nanti, `src/widgets/window.rs:59-61`) belum
didefinisikan: pola contoh pengguna menaruh `window_end()` *di dalam*
`if`, jadi bila suatu hari `begin()` bisa `false` tetapi stack sudah
terdorong, contoh resmi akan membocorkan stack. Definisikan sekarang:
`false` berarti tidak ada yang didorong dan `window_end` tidak boleh
dipanggil — atau sebaliknya.

**S2. Widget kustom hanya bisa komposisi, dan itu tidak didokumentasikan.**
Trait `Widget` (`src/widget.rs:17-28`) adalah jalur ekstensi yang
dijanjikan, tetapi `allocate`, `draw`, dan `interact` semuanya
`pub(crate)` (`src/context.rs:374,417,471`). Widget buatan pengguna
tidak bisa mengalokasikan rect sendiri, menggambar primitif sendiri,
atau memakai logika klik bersama — hanya bisa menyusun widget bawaan.
Itu pilihan yang sah, tetapi harus disadari dan ditulis; bila tidak,
pengguna pertama yang butuh widget kustom sungguhan akan menabrak
tembok. Inkonsistensi terkait: hanya `Button` dan `Label` yang punya
struct builder; checkbox/slider/text_input/separator tidak
(`src/widgets/mod.rs:16-18`).

**S3. Input teks: grapheme, urutan event, dan fokus keyboard.**
Kursor bergerak per *scalar* Unicode, bukan grapheme cluster: satu
Backspace pada `e` + combining acute hanya menghapus aksennya
(terbukti), dan emoji ZWJ akan terpotong di tengah. `Input` menyimpan
teks dan tombol terpisah (`src/input.rs:85-89`) sehingga urutan dalam
satu frame hilang: Backspace-lalu-ketik-`x` pada `"a"` menghasilkan
`"a"`, bukan `"x"` (terbukti). Tidak ada modifier (Ctrl/Shift/Alt),
sehingga seleksi, clipboard, dan shortcut tidak mungkin; `Key::Tab`
dikenali tetapi tidak melakukan apa-apa (tidak ada traversal fokus);
tombol yang fokus tidak bisa diaktifkan dengan Space/Enter; dan setiap
widget yang diklik — termasuk title bar window — mencuri fokus keyboard
(`src/context.rs:482-485`, terbukti title bar melepas fokus field teks
tetapi `wants_keyboard_input` tetap `true` karena window yang fokus).
Klik di luar field hanya melepas fokus bila field itu digambar frame
ini (`src/widgets/text_edit.rs:38-44`).

**S4. Window: cascade, layout induk, dan state yang tak pernah dibersihkan.**
Posisi awal berjenjang dihitung dari jumlah window yang *sedang terbuka*
(`src/widgets/window.rs:126`), jadi window yang dibuka berurutan (pola
normal) semuanya mulai di (20,20) persis bertumpuk (terbukti). Window
juga mengalokasikan ukurannya di layout induk
(`src/widgets/window.rs:177`) walau posisi gambarnya absolut dan bisa
diseret — widget sesudah window selalu diletakkan di bawah ukuran
default window, tidak peduli window-nya ada di mana. Window bisa diseret
keluar layar dan hilang selamanya (tidak ada clamp ke `window_size`),
scroll tidak punya batas bawah (konten bisa digulir sampai hilang), dan
`windows`/`text_cursors` HashMap (`src/state.rs:32-34`) tidak pernah
dibersihkan: label dinamis (mis. window per dokumen) membocorkan memori
sepanjang umur aplikasi. Perbaikan K1 (last-seen frame) menyelesaikan
sebagian besar ini sekaligus.

**S5. Kejanggalan layout dan tidak adanya validasi ukuran.**
Kolom vertikal di dalam baris horizontal mengonsumsi *seluruh* lebar
tersedia, bukan lebar kontennya (`src/context.rs:314-315`; probe:
kursor melompat ke x=808 di window 800px setelah kolom sempit).
`horizontal(|_| {})` kosong tetap menambah spacing vertikal
(`src/context.rs:289-295`; probe: y 0→6). `set_cursor_pos` tidak
menyinkronkan `start_x`/`start_y` sehingga `remaining_width` dan
perhitungan lebar terpakai sesudahnya salah. Tidak ada wrapping/clamp:
slider dan text field punya lebar minimum keras (40px + label) yang
meluber keluar window kecil (probe: rect 183px di window 120px).
Style dan ukuran tidak divalidasi sama sekali: `font_size` negatif
menghasilkan rect berukuran negatif dan kursor layout yang berjalan
mundur (terbukti), ukuran window nol/negatif dan NaN di mana pun
diterima diam-diam. Untuk library yang mengklaim human-friendly,
sanitasi di batas (`begin_frame`, setter style) lebih baik daripada
geometri negatif yang membingungkan.

**S6. Area interaksi slider/text mencakup labelnya.** ✅ *Selesai pada Tahap 4 (2026-12-21); lihat status di atas.*
`interact` dipanggil dengan rect penuh termasuk label
(`src/widgets/slider.rs:36`, `src/widgets/text_edit.rs:46`). Untuk
checkbox itu benar; untuk slider, mengklik label melompatkan nilai ke
maksimum karena rasio dihitung dari posisi mouse terhadap track
(terbukti). Hover juga menyala di atas label. Pisahkan rect interaksi
(track/field) dari rect layout.

**S7. Kontrak backend belum lengkap untuk wgpu/font nyata.** ✅ *Selesai pada Tahap 1 (2026-12-21); lihat status di atas.*
Yang belum terdefinisi dan akan ditanyakan backend pertama:
skala DPI (`pixels_per_point` tidak ada di `Input`/`DrawData` — semua
"piksel logis" tanpa cara mengonversi); ruang warna (sRGB atau linear?
alpha premultiplied atau tidak? `Color::to_f32_array` tidak mengonversi
gamma, `src/style.rs:42-49`); border digambar di dalam atau di luar
rect, dan rounding di-clamp ke setengah ukuran atau tidak; ujung garis
(cap) untuk `Line`; posisi teks adalah kiri-atas kotak em atau baseline
(backend font butuh ascent yang tidak diketahui core); identitas font
(family/weight tidak ada di `DrawCommand::Text`); dan tidak ada
texture/image, path/polygon, atau mesh. Enum publik `DrawCommand`,
`Key`, `MouseButton` tidak `#[non_exhaustive]`, dan `Style`/`Colors`/
`Input`/`DrawData` semua field-nya publik — menambah satu field/varian
saja adalah breaking change bagi siapa pun yang mengonstruksi/match
secara exhaustif. Ini murah diperbaiki sekarang, mahal nanti.

**S8. Permukaan API publik terlalu lebar dan sedikit tidak konsisten.**
Semua modul publik (`src/lib.rs:55-65`) sehingga jalur seperti
`foxgui::context::FoxGui` dan `foxgui::id::split_label` ikut menjadi API
semver; `Id(pub u64)` bisa dipalsukan pengguna (`src/id.rs:22`);
`DrawList::push/clear` publik; `make_id` publik. Penamaan tidak seragam:
`window_end` vs `end_horizontal`/`end_frame`, modul `text_edit` vs
method `text_input`, `slider_int` vs `slider`, builder `position()/size()`
vs konvensi `with_*` yang dipakai `Input`. `push_id` tidak punya bentuk
closure padahal `horizontal`/`window` punya; `style_mut` mengubah style
global tanpa scope push/pop sehingga perubahan bocor ke widget
berikutnya; tidak ada keadaan *disabled* untuk widget mana pun (kebutuhan
dasar GUI), tidak ada kontrol lebar widget, tooltip, atau placeholder.
Tidak ada modul `prelude`.

**S9. `context.rs` adalah god object; pengukuran teks terkunci di dalamnya.**
501 baris memegang lifecycle, ID stack, layout API, clip stack, logika
interaksi, dan `measure_text` (`src/context.rs:330-343`). Widget
mengakses internal lewat banyak accessor `pub(crate)` termasuk
`state_mut()` yang mengekspos seluruh `GuiState`. Di dalam satu crate
ini masih terkendali, tetapi batas modulnya lebih berupa konvensi
daripada penegakan — migrasi ke workspace nanti akan menemukan
ketergantungan yang tidak terlihat dari struktur folder. Pengukuran teks
hardcoded di context juga berarti font atlas nyata belum punya titik
suntik; lebar per karakter yang seragam salah untuk CJK/emoji/combining
mark, jadi layout akan bergeser begitu font asli dipasang (lihat D4).

**S10. Model input masih terlalu kecil untuk platform nyata.**
`Key` hanya 12 varian tanpa modifier; tombol mouse kanan/tengah
dikenali `Input` tetapi tidak dipakai widget mana pun dan `Response`
tidak punya `secondary_clicked`/`dragged`/double-click; `keys_pressed`
Vec bisa berisi duplikat; `Input::default()` mengarang ukuran 800×600
dan posisi mouse (-1,-1) yang bisa men-hover widget di koordinat
negatif; tidak ada touch/pen/gamepad/IME composition. Semantik waktu
`wants_mouse_input`/`wants_keyboard_input` (sebelum frame? sesudah?)
tidak didokumentasikan, padahal backend harus memutuskan berdasarkan
nilai itu.

**S11. Cakupan test kuat di jalur bahagia, tipis di risiko.**
28 test yang ada bagus untuk perilaku dasar, tetapi tidak satu pun
menyentuh: widget hilang saat aktif/fokus, window tumpang tindih, clip
bersarang, ID duplikat, Unicode di luar ASCII, NaN/range terbalik,
penyalahgunaan lifecycle, vertikal-di-dalam-horizontal, style negatif,
atau klik label slider — persis daftar temuan di atas. Probe review ini
membuktikan celah-celah itu nyata. Test regresi untuk K1–K4 sebaiknya
masuk bersama perbaikannya.

### Rendah — catat, perbaiki sambil jalan

- Separator selalu ber-ID sama (`src/widgets/separator.rs:19`) dan label
  kosong menghasilkan ID yang sama dengan ID scope-nya sendiri
  (`Id::derive(parent, "") == parent`, terbukti) — `button("")` dan
  `checkbox("")` bertabrakan. Deteksi ID duplikat per frame (D7)
  menutup kelas masalah ini.
- Tombol kedua berlabel identik tidak pernah bisa diklik (terbukti):
  `interact` pertama pada frame lepas membersihkan `active` bersama.
  Dokumentasi `##` ada, tetapi tidak ada peringatan saat tabrakan
  benar-benar terjadi.
- Label tidak mengeset `hot`, jadi `wants_mouse_input` tidak konsisten
  antar-jenis widget.
- Alokasi per frame: judul window di-`to_string()` setiap frame
  (`src/widgets/window.rs:95`), setiap teks draw command mengalokasi
  `String`, `text_input`/`keys_pressed` di-clone saat field fokus.
  Wajar untuk MVP; catat sebelum mengklaim performa.
- `derive_index` dan `derive` tidak punya pemisah domain: indeks `1`
  dan string `"\u{1}\0\0…"` menghasilkan ID sama. Teoretis, tetapi
  murah diberi tag domain.
- `elapsed_time` `f32` kehilangan presisi setelah berjam-jam berjalan;
  kedip kursor akan ikut kasar.
- Metadata publikasi belum lengkap: `Cargo.toml` tanpa `repository`,
  `homepage`, `documentation`; CI hanya stable di Ubuntu (tidak ada
  MSRV 1.70 yang diklaim `rust-version`, tidak ada Windows/macOS).
- Dokumentasi Bahasa Indonesia dengan API Bahasa Inggris adalah pilihan
  yang sah, tetapi harus disadari sebagai keputusan audiens (D8).

## Opsi & rekomendasi untuk keputusan terbuka

Kriteria yang sama untuk semua keputusan: ergonomi pemula, keamanan
compile-time, fleksibilitas backend, kompleksitas implementasi, dan
kemudahan migrasi dari kode sekarang.

### D1. Penegakan lifecycle frame

| Opsi | Ergonomi | Compile-time | Kompleksitas | Migrasi |
| --- | --- | --- | --- | --- |
| A. Status quo + guard runtime (`assert!` di semua build untuk widget di luar frame, `#[must_use]` pada `WindowBuilder`) | Tetap seperti contoh pengguna | Lemah, tapi error-nya keras dan jelas | Rendah | Nol |
| B. Typestate: `begin_frame` mengembalikan `Frame<'_>` dan widget adalah method `Frame` | Berubah total; contoh pengguna tidak lagi berlaku | Kuat: lupa `end_frame`/widget di luar frame tidak ter-compile | Sedang; borrow di closure bersarang perlu dipikirkan | Breaking |
| C. Closure utama `gui.frame(input, \|gui\| …)` + begin/end dipertahankan | Sangat aman untuk pemula, sedikit lebih asing | Kuat untuk jalur closure | Rendah | Aditif |

**Rekomendasi: A sekarang, C sebagai jalur yang didokumentasikan untuk
pemula, B hanya bila sebelum 1.0 terbukti guard runtime tidak cukup.**
Contoh API pengguna adalah aset; jangan korbankan untuk kemurnian
typestate sebelum ada bukti masalahnya nyata. Yang tidak boleh
dibiarkan adalah keadaan sekarang: diam-diam salah di release.

### D2. Gaya window: begin/end vs closure vs RAII guard

| Opsi | Ergonomi | Keamanan | Catatan |
| --- | --- | --- | --- |
| A. `begin()`/`window_end()` sebagai gaya utama (status quo contoh) | Familiar bagi yang kenal immediate-mode | Bisa lupa `window_end`; kontrak `false` belum jelas (S1) | Pertahankan demi contoh pengguna |
| B. `show(\|gui\| …)` sebagai gaya utama yang didokumentasikan, begin/end tetap ada | Sedikit lebih Rust-idiomatik | Tidak bisa lupa menutup; panic di closure tetap menutup? (belum — perlu guard Drop internal) | Sudah terimplementasi |
| C. RAII guard `let mut w = gui.window(..).begin(); w.label(..)` | Berubah dari contoh; guard meminjam `gui` sehingga semua panggilan lewat guard | Terkuat | `DerefMut` ke `FoxGui` bisa membuatnya mulus, tetapi membingungkan pemula |

**Rekomendasi: B.** Dokumentasikan `show` sebagai gaya yang disarankan,
pertahankan begin/end, definisikan kontrak `begin() == false`, dan buat
`show`/`horizontal`/`vertical` aman terhadap panic dengan guard internal.
**Menunggu keputusan Rinda** karena ini menyentuh contoh API yang beliau
tetapkan sendiri.

### D3. Model oklusi / z-order

| Opsi | Kebenaran visual | Kompleksitas | Efek samping |
| --- | --- | --- | --- |
| A. First-wins (status quo), didokumentasikan | Salah untuk window tumpang tindih | Nol | Klik menembus window; scroll ganda |
| B. Hit-test ditunda: kumpulkan kandidat, putuskan yang teratas di akhir frame | Benar | Tinggi | `Response` dibutuhkan segera oleh aplikasi — berarti hover/klik terlambat satu frame atau harus diprediksi |
| C. Rect window frame sebelumnya dipakai untuk gating: hanya window teratas di bawah mouse yang menerima scroll/klik, `wants_mouse` dari rect window | Benar untuk window (kasus yang penting); widget lepas tetap first-wins | Sedang | Satu frame lag untuk window baru/bergerak; perlu menyimpan urutan window antar-frame |

**Rekomendasi: C untuk window + dokumentasikan first-wins untuk widget
lepas.** Ini pola yang dipakai banyak immediate-mode GUI dan cukup untuk
backend pertama. **Menunggu keputusan Rinda** karena menentukan rasa
interaksi FoxGui secara keseluruhan.

### D4. Pengukuran teks & font

| Opsi | Fleksibilitas backend | Kompleksitas | Risiko |
| --- | --- | --- | --- |
| A. Trait `TextMeasurer` disuntikkan ke `FoxGui` (backend menyediakan metrik) | Tinggi | Rendah–sedang | Layout bergantung kualitas measurer; shaping/RTL tetap urusan backend |
| B. Core memiliki font atlas + shaping sendiri | Rendah (core tahu font) | Tinggi | Melanggar semangat "core tanpa dependensi" bila memakai crate font |
| C. Backend menggambar teks, core hanya menebak (status quo) | — | Nol | Layout bergeser dari gambar nyata; tidak layak untuk rilis |

**Rekomendasi: A dalam waktu dekat**, dengan kontrak eksplisit siapa
yang bertanggung jawab atas shaping, RTL, dan grapheme. Keputusan
tentang grapheme (S3) sebaiknya diambil bersamaan: tanpa dependensi
eksternal, segmentasi grapheme penuh berarti menulis tabel Unicode
sendiri — pertimbangkan apakah itu masuk core atau jadi fitur opsional.

### D5. Kontrak draw command

| Opsi | Backend wgpu | Fleksibilitas | Kompleksitas core |
| --- | --- | --- | --- |
| A. Primitif semantik (status quo: rect/circle/line/text/clip) | Backend men-tessellate tiap frame | Tinggi (software renderer pun bisa) | Rendah |
| B. Mesh vertex/index + texture id | Langsung upload ke GPU | Rendah; core harus tahu atlas | Tinggi |
| C. Hibrida: primitif sekarang, jalur mesh ditambah bila terbukti perlu | Bertahap | Tinggi | Sedang |

**Rekomendasi: A/C — pertahankan primitif, tetapi definisikan
semantiknya sekarang** (clip intersect, border di dalam rect, rounding
di-clamp, cap garis, baseline teks, ruang warna, DPI) dan tambahkan
`#[non_exhaustive]`. Prototipe backend wgpu adalah ujian sebenarnya;
jangan mendesain mesh sebelum prototipe itu ada.

### D6. Akses low-level untuk widget kustom

| Opsi | Ekosistem | Permukaan API | Risiko |
| --- | --- | --- | --- |
| A. Komposisi saja, didokumentasikan jujur | Terbatas | Kecil | Pengguna lanjut mentok |
| B. API publik minimal `allocate`/`interact`/`draw` (mungkin lewat tipe `Ui`/`Painter`) | Widget kustom sungguhan | Sedang, harus dirancang hati-hati | Mengunci internal jadi API semver |
| C. Buka `pub(crate)` menjadi `pub` apa adanya | Cepat | Besar dan bocor (state_mut dll.) | Utang semver |

**Rekomendasi: A sekarang dengan dokumentasi jujur, B dirancang sebelum
1.0** berdasarkan kebutuhan widget bawaan berikutnya (mis. combo box
atau tabel akan memaksa pertanyaan ini). Jangan C.

### D7. Deteksi ID duplikat

| Opsi | Ergonomi | Risiko |
| --- | --- | --- |
| A. Dokumentasi saja (status quo) | Pemula menabrak diam-diam (tombol kedua tak bisa diklik) | Tinggi untuk pemula |
| B. `HashSet` ID per frame, `debug_assert`/peringatan saat duplikat | Kesalahan ketahuan saat pengembangan | Biaya kecil per frame; perlu pengecualian untuk label/separator |
| C. Suffix otomatis berdasarkan urutan kemunculan | "Selalu bekerja" | ID tidak stabil saat daftar berubah — state berpindah widget secara diam-diam |

**Rekomendasi: B.** C adalah jebakan klasik immediate-mode; hindari.

### D8. Bahasa dokumentasi & audiens

Dokumentasi saat ini Bahasa Indonesia, API Bahasa Inggris. Opsi:
(A) pertahankan — unik dan ramah kontributor Indonesia, membatasi
audiens global; (B) Inggris sebagai utama, Indonesia sebagai terjemahan;
(C) bilingual penuh — beban pemeliharaan ganda. Ini keputusan identitas
project. **Menunggu keputusan Rinda**, idealnya sebelum publikasi
pertama agar README dan docs.rs konsisten.

## Keputusan yang menunggu pilihan Rinda

1. **D2** — Apakah `show(closure)` menjadi gaya window yang
   didokumentasikan sebagai utama, dengan begin/end tetap dipertahankan?
2. **D3** — Model oklusi: gating window berbasis frame sebelumnya
   (rekomendasi) atau terima first-wins untuk MVP backend pertama?
3. **D8** — Bahasa dokumentasi utama: Indonesia, Inggris, atau bilingual?
4. **Semantik slider tidak valid** (K4): range terbalik ditukar diam-diam,
   di-`debug_assert`, atau panic dengan pesan jelas? Nilai NaN diganti
   `min` atau dibiarkan dan hanya draw-nya yang diamankan?
5. **Seberapa ketat guard lifecycle** (D1): `assert!` keras di release
   untuk widget di luar frame, atau cukup `debug_assert` + dokumentasi?
6. **Grapheme & Unicode** (S3/D4): terima per-scalar untuk sekarang,
   tulis segmentasi sendiri di core, atau izinkan dependensi opsional
   khusus teks?

Keputusan lain di dokumen ini (clip intersect, `#[non_exhaustive]`,
sanitasi ukuran, deteksi ID duplikat, perbaikan cascade/scroll/layout)
adalah rekomendasi teknis yang tidak mengubah bentuk API dan bisa
dikerjakan tanpa menunggu, setelah Rinda menyetujui arahnya.

## Urutan langkah berikutnya yang disarankan

1. **Perbaiki yang kritis (K1–K4)** beserta test regresinya: pembersihan
   active/focus berbasis last-seen frame (sekalian GC state window &
   kursor teks), clip intersect + semantik tertulis, sanitasi slider,
   dan gating oklusi window sesuai keputusan D3.
2. **Guard penyalahgunaan**: `#[must_use]` pada `WindowBuilder`, assert
   lifecycle, kontrak `begin() == false`, deteksi ID duplikat di debug,
   dan perbaiki doc comment `end_frame` yang tidak sesuai kode.
3. **Kunci kontrak backend sebelum menulis backend**: definisi semantik
   draw command, `#[non_exhaustive]`, skala DPI di `Input`/`DrawData`,
   ruang warna, dan trait `TextMeasurer` (D4/D5).
4. **Prototipe backend wgpu + winit** sebagai validasi kontrak, bukan
   fitur lengkap: satu window, rect/teks/clip, input mouse/keyboard.
   Temuan prototipe menentukan apakah primitif cukup (D5) dan apakah
   batas modul siap dipisah.
5. **Polish API**: keadaan disabled, scope style & `id_scope` closure,
   penyeragaman penamaan, penyempitan permukaan publik (modul privat +
   re-export), metadata publikasi, CI MSRV/multi-OS.
6. **Migrasi workspace** (`foxgui-types`/`foxgui-core`/backend/facade)
   hanya setelah backend membuktikan batasnya — sesuai rencana awal,
   dan sekarang dengan daftar ketergantungan nyata dari review ini
   (terutama `context.rs` sebagai god object, S9).

## Verifikasi

- Seluruh `src/` (~2.600 baris), `tests/`, `docs/architecture.md`, dan
  `Cargo.toml` dibaca langsung.
- `cargo test` di repo: **28 lulus, 0 gagal** (11 unit, 7 integration
  interaksi, 6 integration layout/draw, 4 doctest).
- `cargo clippy --all-targets -- -D warnings` di repo: **bersih**.
- 19 probe test sementara di crate terpisah di luar repo membuktikan
  temuan perilaku yang ditandai "terbukti" di atas; probe tidak
  ditinggalkan di repository dan tidak ada kode/API yang diubah oleh
  review ini.
