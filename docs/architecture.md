# Arsitektur FoxGui

Dokumen ini menjelaskan keputusan desain FoxGui: mengapa bentuknya
seperti ini, bagaimana data mengalir, dan bagaimana ia akan tumbuh.

## Keputusan utama: workspace dua crate

FoxGui dimulai sebagai satu crate pada MVP, lalu bermigrasi ke Cargo
workspace ketika backend pertama benar-benar
ada — persis seperti direncanakan: migrasi bersifat mekanis karena
batas modul core sudah mengikuti batas crate.

```text
crates/
├── foxgui/                  # core: nol dependensi eksternal
└── foxgui-backend-wgpu/     # backend: wgpu + winit + glyphon
```

- **Core (`foxgui`)** tidak berubah API-nya saat dipindah dan tetap
  tanpa dependensi, `forbid(unsafe)`, tanpa global state. Ia tidak
  tahu wgpu/winit sama sekali.
- **Backend (`foxgui-backend-wgpu`)** satu crate dengan modul
  terpisah jelas: `platform` (event winit → `Input`), `tessellate`
  (geometri murni `DrawData` → segmen segitiga/teks, teruji tanpa
  GPU), `renderer` (wgpu + teks glyphon), dan `app` (runner window
  + frame loop). Crate backend-winit terpisah belum dibuat: belum ada
  renderer kedua yang akan memakainya.
- Versi dependensi bersama dikunci di `workspace.dependencies` root:
  wgpu 30 (bukan 31, karena glyphon 0.12 bergantung pada wgpu 30),
  winit 0.30, glyphon 0.12, pollster 0.4.
- Renderer mempertahankan painter's order persis kontrak: segmen
  bentuk/teks dengan clip masing-masing di-submit berurutan dalam
  render pass terpisah. Target sRGB menerima warna linear (blending
  linear), target non-sRGB menerima sRGB apa adanya.
- Teks digambar glyphon dengan font sistem dan diukur
  `CosmicTextMeasurer` yang berbagi satu `FontSystem`
  cosmic-text yang sama dengan renderer (modul `text` backend),
  membentuk buffer shaping lewat helper yang sama, meng-cache
  hasil ukur per teks+ukuran (batas 512 entri), dan jatuh ke
  aproksimasi core bila tidak ada font sistem. Runner memasang
  measurer itu otomatis sebelum frame pertama; keluarga font
  dipilih lewat `AppConfig::font_family`.
- Loop redraw berkelanjutan dibatasi vsync: sederhana dan benar
  untuk kursor berkedip/drag/hover; invalidasi on-demand menyusul.

## Aliran data satu frame

```text
Platform (winit/SDL/OS)          Aplikasi Anda
        │                              │
        │ event                        │ state (bool, f32, String)
        ▼                              ▼
   ┌─────────┐   Input    ┌──────────────────────────────┐
   │ Backend │ ─────────► │ FoxGui::begin_frame(input)   │
   └─────────┘            │   gui.window(...).begin()    │
        ▲                 │   gui.button(...).clicked()  │
        │                 │   gui.slider(..., &mut nilai)│
        │ DrawData        │   gui.window_end()           │
        └──────────────── │ FoxGui::end_frame()          │
                          └──────────────────────────────┘
   Backend renderer menggambar DrawCommand satu per satu
   (rect, lingkaran, garis, teks, clip) dalam urutan daftar.
```

Tiga kontrak yang memisahkan core dari dunia luar (persisnya di
[`backend-contract.md`](backend-contract.md)):

- **`Input`** — snapshot satu frame dari platform: mouse, keyboard,
  teks yang diketik, scroll, delta time, ukuran area gambar.
- **`Response`** — hasil interaksi widget yang langsung dibaca aplikasi.
- **`DrawData` / `DrawCommand`** — perintah gambar primitif untuk
  renderer. Core tidak menggambar apa pun sendiri.

Karena kontraknya berupa data biasa, core dapat diuji tanpa window:
integration test di `crates/foxgui/tests/` menyusun `Input` secara
manual, mensimulasi klik/drag/ketik frame demi frame, dan memeriksa
`Response` serta draw list. Contoh headless ada di
`crates/foxgui/examples/`; demo window sungguhan ada di
`crates/foxgui-backend-wgpu/examples/demo_window.rs`.

## Tanggung jawab modul

- **`text`** — trait `TextMeasurer`: titik suntik metrik font backend;
  bawaan core adalah `ApproxTextMeasurer` (aproksimasi deterministik).
- **`context`** — `FoxGui`: lifecycle frame, input aktif, style aktif,
  ID stack, layout stack, clip stack, draw list, dan logika interaksi
  bersama (hover/tekan/klik). Satu instance = satu GUI; tanpa global state.
- **`input`** — tipe input platform-agnostic (`Input`, `MouseButton`, `Key`).
- **`id`** — identitas widget: hash FNV-1a deterministik dari label dan
  ID stack, plus pemisah `##` (tampilan vs identitas).
- **`layout`** — mesin layout berbasis kursor. Frame layout vertikal
  menggeser kursor ke bawah, frame horizontal ke kanan sambil mengingat
  tinggi baris. Sengaja sederhana dan mudah diprediksi; bukan flexbox.
- **`style`** — `Color` RGBA, palet `Colors`, dan parameter `Style`
  (font size, spacing, padding, rounding, border).
- **`state`** — state interaksi yang bertahan antar-frame: widget
  hot/active/focused, kursor teks, posisi & scroll window. Nilai widget
  *tidak* disimpan di sini; itu milik aplikasi.
- **`response`** — hasil satu pemanggilan widget.
- **`draw`** — `DrawCommand`, `DrawList`, `DrawData`.
- **`widget`** — trait `Widget` sebagai jalur ekstensi widget kustom
  (`gui.add(widget)`), di samping method bawaan yang lebih ergonomis.
- **`widgets/*`** — satu file per widget. Setiap widget dalam satu
  pemanggilan: menghitung ukuran, mengalokasikan area layout, memproses
  input, mencatat draw command, mengembalikan `Response`.

## Interaksi: hot / active / focused

- **Hot**: widget di bawah mouse pada frame ini.
- **Active**: widget yang ditekan dan mouse masih ditahan. Klik
  terdaftar saat tombol dilepas *di atas widget yang sama*, sehingga
  menyeret mouse keluar membatalkan klik. Slider memakai keadaan aktif
  untuk drag, termasuk saat mouse keluar dari track (nilai di-clamp).
- **Focused**: widget pemegang fokus keyboard. Hanya input teks dan
  slider (panah kiri/kanan) yang mengambilnya; klik button, checkbox,
  title bar/badan window, label, atau area kosong melepas fokus
  sebelumnya, sehingga `wants_keyboard_input()` hanya `true` selama
  pengonsumsi keyboard terfokus. Enter/Escape pada field teks juga
  melepas fokus.

Setiap widget interaktif mencatat frame terakhir ia terlihat
(*last-seen*). Di `end_frame`, `active`/`focused` yang widgetnya tidak
digambar pada frame itu dibersihkan, sehingga UI kondisional — misalnya
tombol yang menutup panelnya sendiri saat ditekan, atau field teks yang
disembunyikan saat fokus — tidak membuat interaksi macet selamanya dan
`wants_keyboard_input()` tidak stuck `true`. State persisten per-widget
(posisi/scroll window, kursor teks) dipertahankan 3600 frame setelah
terakhir dibangun (agar window yang disembunyikan sebentar mengingat
posisinya), lalu dibersihkan agar label dinamis tidak membocorkan
memori sepanjang umur aplikasi. Konten di dalam window collapsed
tetap dibangun setiap frame (suppressed: tidak digambar/interaktif),
jadi state persistennya dipertahankan selama itu, tetapi
`active`/`focused`-nya tetap dibersihkan. State programatik dari
`set_window_collapsed` sebelum window pertama muncul juga
dipertahankan dengan aturan retensi yang sama. Dua widget interaktif
dengan Id yang sama dalam satu frame panic dengan pesan yang
menyebut labelnya, alih-alih diam-diam berbagi state.

## Oklusi / z-order

Urutan gambar adalah painter's order (yang digambar belakangan di atas),
dan hit-test menghormatinya untuk window: hanya window **teratas** di
bawah mouse yang menerima klik dan scroll, widget di dalam window yang
tertutup window lain tidak hover/klik, widget lepas yang digambar
sebelum window berada di bawahnya dan terhalang, dan badan window
dianggap milik GUI oleh `wants_mouse_input()` (klik tidak tembus ke
aplikasi). Widget yang sedang diseret (active) tetap menerima mouse di
mana pun (drag capture).

Karena `Response` dibutuhkan aplikasi segera saat widget dipanggil,
urutan gambar frame ini belum diketahui ketika widget pertama diproses.
Gating oklusi karena itu memakai susunan rect window **frame
sebelumnya**.
Konsekuensinya jeda satu frame untuk window yang baru muncul atau baru
berpindah menutupi widget lain; mulai frame berikutnya gating-nya
tepat. Di antara widget lepas yang saling tumpang tindih tanpa window,
yang pertama diproses memenangkan interaksi (first-wins).

## Clipping

Clip adalah stack, dan clip efektif adalah **irisan** seluruh clip yang
aktif. Core menghitung irisan itu sendiri: `DrawCommand::PushClip`
membawa rect efektif yang sudah di-intersect dengan clip induknya,
backend cukup mengganti scissor-nya dengan rect itu dan memulihkan clip
sebelumnya pada `PopClip` (kontrak persisnya di dokumentasi modul
`draw`). Clip awal adalah seluruh area gambar (`DrawData::window_size`),
pasangan push/pop dalam `DrawData` selalu seimbang, dan hit-test memakai
clip efektif yang sama sehingga area terlihat dan area terklik sepakat.

## Semantik slider tidak valid

Slider tidak pernah panic dan tidak menghasilkan draw command
NaN/inf: range terbalik ditukar, batas `NaN` diganti batas lainnya
(keduanya `NaN` menjadi `0.0..=0.0`), batas tak hingga di-clamp ke
`±f32::MAX`, nilai `NaN` menjadi batas bawah, dan nilai di luar range
di-clamp. `slider_int` dihitung dengan aritmetika integer/`f64` (bukan
lewat `f32`), sehingga nilai di atas 2^24 tidak berubah diam-diam tanpa
interaksi.

## Pengukuran teks: trait `TextMeasurer`

Core belum memiliki font, jadi pengukuran diabstraksikan di balik trait
`TextMeasurer` (modul `text`, keputusan D4 review arsitektur). Bawaan
core adalah `ApproxTextMeasurer`: lebar `0.6 * font_size` per karakter
(`0.35` untuk spasi), tinggi sama dengan `font_size` — deterministik
dan cukup untuk layout MVP, tetapi **tidak akurat** untuk font nyata;
jangan mengandalkan lebarnya untuk keselarasan piksel-sempurna.

Backend font memasang metrik sebenarnya sekali lewat
`gui.set_text_measurer(...)` dan seluruh widget langsung memakainya,
tanpa perubahan API widget. Backend wgpu resmi melakukannya
otomatis di runner: `CosmicTextMeasurer` dan renderer
glyphon berbagi satu `FontSystem` cosmic-text (`Arc<Mutex<…>>`,
karena shaping butuh `&mut` sedangkan `measure` menerima `&self`
dan trait object core mensyaratkan `Send`) serta helper shaping
yang sama, dengan tinggi kotak baris `font_size * 1.2` di kedua
sisi dan cache hasil ukur terbatas. Tanpa font sistem, measurer
jatuh ke aproksimasi core dan tidak panic; tidak ada font bundel
di repository. Measurer disimpan sebagai trait object
(`Box<dyn TextMeasurer + Send>`) agar tipe font backend tidak merembet
menjadi parameter generik `FoxGui`; closure `Fn(&str, f32) -> Vec2`
juga memenuhi trait. Kontrak hasil ukur (advance width + tinggi kotak
baris) dan kewajiban backend ada di `backend-contract.md` butir 6.

## Kontrak backend & guard lifecycle

Kontrak persis core↔backend dikunci di `backend-contract.md`:
koordinat piksel logis asal kiri-atas dengan `pixels_per_point` untuk
DPI (backend platform membagi event fisik menjadi logis, core tidak
mengalikan apa pun, renderer mengalikan geometri logis menjadi fisik
tepat satu kali), warna sRGB alpha lurus, semantik
border-di-dalam-rect/rounding/line butt-cap/teks kotak baris, clip
efektif, dan `#[non_exhaustive]` pada enum/struct yang akan berkembang
(`DrawCommand`, `Key`, `MouseButton`, `Input`, `DrawData`,
`DrawSummary`).

Penyalahgunaan lifecycle (widget di luar frame, `begin_frame` ganda,
`end_frame`/`window_end`/`pop_id`/layout tak seimbang) panic dengan
pesan jelas di semua build (keputusan D1), `WindowBuilder`/`Button`/
`Label` adalah `#[must_use]`, dan kontrak `begin() == false`
didefinisikan: tidak ada yang didorong dan `window_end` tidak boleh
dipanggil.

## Window: collapse, resize, scroll

State persisten window (`WindowState`) menyimpan posisi, ukuran,
status collapsed, scroll, dan tinggi konten terukur frame terakhir.
Collapse lewat chevron kanan title bar atau klik ganda title bar;
saat collapsed `begin()` tetap `true` dan `window_end()` tetap
wajib, tetapi konten yang dibangun di dalamnya ter-*suppress*:
tidak digambar, tidak interaktif, tidak menggeser layout, dan rect
yang didaftarkan untuk oklusi hanya setinggi title bar. Resize dari
tepi kanan/bawah/sudut kanan-bawah mengubah ukuran persisten dengan
batas minimum `MIN_WINDOW_SIZE`; bentuk kursor diminta core lewat
`DrawData::mouse_cursor` dan diterapkan backend. Interaksi chrome
(sudut resize, scrollbar, tepi resize, chevron, title bar)
diinteraksikan sebelum konten dengan aturan first-wins, sehingga
menang atas widget yang tumpang tindih di dekat tepi.

`Input::scroll_delta.y` positif berarti gulir ke bawah, dalam satuan
"notch"/baris roda mouse. Window teratas di bawah mouse menggeser
kontennya 24 piksel per satuan dan men-clip konten ke area window;
window yang tertutup window lain tidak ikut bergulir. Tinggi konten
diukur di `window_end`; scroll selalu di-clamp ke
`0..=content_height - viewport`, dan scrollbar vertikal (thumb
proporsional yang dapat diseret, klik track melompat satu halaman)
tampil hanya saat konten melebihi viewport, dengan lebar konten
dikurangi lebar scrollbar agar widget tidak berada di bawahnya.

## Yang sengaja belum ada

Clipboard/IME, close window, menu, tabel, docking, layout
lanjutan, animasi, dan aksesibilitas. Seleksi teks sudah ada
(Shift+panah/Home/End, drag, klik ganda kata, Ctrl/Cmd+A) di atas
state anchor+kursor per field. (Font
atlas/metrik teks asli selesai lewat atlas internal
glyphon + `CosmicTextMeasurer`; shaping kompleks/RTL mengikuti
cosmic-text, dan kursor core bergerak per grapheme cluster lewat
segmentasi praktis buatan sendiri di `grapheme.rs` — subset
UAX #29 tanpa dependensi.) Semuanya direncanakan di atas fondasi ini tanpa mengubah
kontrak `Input`/`Response`/`DrawData` secara fundamental.

## Prinsip yang dijaga

- KISS, separation of concerns, composition over inheritance,
  explicit over implicit.
- Zero unnecessary global state; `#![forbid(unsafe_code)]`.
- API publik minimal tetapi ekspresif; readability di atas optimasi
  prematur.
- Desain orisinal FoxGui: terinspirasi konsep immediate-mode GUI secara
  umum, tanpa menyalin kode atau API library lain.
