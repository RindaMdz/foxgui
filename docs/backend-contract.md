# Kontrak Backend FoxGui

Dokumen ini adalah kontrak persis antara core FoxGui dan backend
renderer/platform (mis. wgpu + winit pada tahap berikutnya). Tujuannya:
penulis backend dapat mengimplementasikan renderer dan integrasi
platform **tanpa menebak** semantik apa pun. Bila perilaku core dan
dokumen ini bertentangan, itu bug — laporkan.

Kontrak ini adalah acuan resmi bagi penulis backend FoxGui.

## 1. Pembagian tanggung jawab

| Pihak | Tanggung jawab |
| --- | --- |
| Backend platform | Menerjemahkan event OS menjadi `Input` satu frame; mengonversi koordinat fisik → logis. |
| Core FoxGui | Layout, interaksi, state, dan menghasilkan `DrawData` (daftar `DrawCommand` primitif). |
| Backend renderer | Menggambar `DrawCommand` apa adanya, dalam urutan daftar, dengan clip dan blending sesuai kontrak ini. |
| Backend font | Menyediakan metrik teks lewat `TextMeasurer` dan menggambar teks yang konsisten dengan metrik itu. |

Core tidak memiliki dependensi eksternal, tidak tahu wgpu/winit/SDL,
dan tidak menggambar apa pun sendiri.

## 2. Koordinat, satuan, dan DPI

- Semua koordinat dan ukuran di `Input`, `Style`, layout, dan
  `DrawCommand` adalah **piksel logis** (*logical points*).
- Titik asal `(0, 0)` adalah sudut kiri-atas area gambar; sumbu X ke
  kanan, sumbu Y ke bawah.
- `Input::window_size` adalah ukuran area gambar dalam piksel logis.
- `Input::pixels_per_point` adalah faktor skala DPI: piksel fisik per
  piksel logis (`2.0` pada layar HiDPI/Retina, `1.0` pada layar biasa).
  Backend mengisinya dari platform (mis. `scale_factor` winit).
- **Siapa mengalikan apa** (agar tidak dobel):
  - Backend platform **membagi** koordinat fisik event (posisi mouse,
    ukuran window fisik) dengan `pixels_per_point` sebelum mengisi
    `Input`. Scroll dan delta time tidak diskalakan.
  - Core **tidak pernah** mengalikan geometri dengan faktor itu. Core
    hanya mensanitasinya (nilai tidak berhingga atau tidak positif
    menjadi `1.0`, nilai berhingga di-clamp ke `0.1..=16.0`) dan
    meneruskannya ke `DrawData::pixels_per_point`.
  - Backend renderer **mengalikan** seluruh geometri logis dengan
    `DrawData::pixels_per_point` tepat satu kali untuk mendapatkan
    piksel fisik framebuffer — termasuk posisi, ukuran, `font_size`,
    ketebalan garis/border, rounding, dan rect clip. Cara termudah:
    pasang transform skala pada proyeksi, dan hitung scissor fisik
    sebagai `round(clip_logis * pixels_per_point)` yang di-clamp ke
    ukuran framebuffer.
- Koordinat boleh berada di luar area gambar (mis. window yang diseret
  keluar layar). Backend memotongnya lewat clip awal (butir 5); core
  memakai clip yang sama untuk hit-test, jadi yang terlihat dan yang
  dapat diklik selalu sepakat.

## 3. Warna

- `Color` adalah RGBA 8-bit per kanal dalam ruang warna **sRGB**
  dengan alpha **lurus** (*straight*, bukan premultiplied). Kanal RGB
  tidak dikalikan alpha.
- `Color::to_f32_array()` mengembalikan `[r, g, b, a]` float
  `0.0..=1.0` **ter-encode sRGB apa adanya** (tanpa konversi gamma).
- `Color::to_linear_f32_array()` mengembalikan RGB yang sudah
  dikonversi sRGB → linear (fungsi transfer sRGB standar), alpha lurus
  apa adanya. Ini bentuk untuk pipeline linear.
- Kewajiban backend:
  - Render target sRGB (mis. format `*Srgb` di wgpu): serahkan nilai
    linear ke shader (atau biarkan format mengonversi), blend dalam
    ruang linear.
  - Render target non-sRGB yang ditampilkan apa adanya: pakai nilai
    sRGB apa adanya dan blend di ruang sRGB. Hasilnya sedikit berbeda
    secara visual; itu pilihan backend, bukan core.
  - Blending adalah src-alpha standar dalam urutan gambar:
    `hasil = src.rgb * src.a + dst.rgb * (1 - src.a)`,
    `hasil.a = src.a + dst.a * (1 - src.a)`. Bila pipeline backend
    memakai premultiplied alpha, backend sendiri yang mem-premultiply
    secara konsisten; core tidak pernah melakukannya.

## 4. Semantik draw command

`DrawData::commands()` adalah daftar dalam **painter's order**:
perintah belakangan digambar di atas perintah sebelumnya. Backend
tidak boleh mengurutkan ulang dengan cara yang mengubah hasil,
termasuk batching melintasi perubahan clip.

`DrawCommand` adalah `#[non_exhaustive]`: backend **wajib** menyediakan
lengan wildcard `_` pada `match` dan mengabaikan perintah yang belum
dikenalnya (bukan panic), agar varian baru tidak mematahkan backend.

### `Rect { rect, color, rounding, border_width, border_color }`

- Isian dan border seluruhnya berada **di dalam** `rect`; border tidak
  memperluas rect. Layout dan hit-test memakai `rect` apa adanya.
- `rounding` adalah radius sudut membulat, di-clamp backend ke
  `0.0..=min(lebar, tinggi) / 2`. Negatif/NaN berarti `0.0` (siku).
- Border adalah cincin di tepi dalam rect setebal `border_width`,
  mengikuti lengkung sudut, berwarna `border_color`.
  `border_width` di-clamp ke `min(lebar, tinggi) / 2`; tidak
  positif/NaN berarti tanpa border.
- Rect berukuran nol/negatif tidak menggambar apa pun.

### `Circle { center, radius, color }`

Lingkaran terisi berpusat di `center`. Radius negatif/NaN tidak
menggambar apa pun.

### `Line { from, to, color, width }`

- Segmen lurus; `width` adalah ketebalan tegak lurus arah garis,
  berpusat pada segmen `from`–`to`.
- Ujung rata (*butt cap*): garis tidak memanjang melewati titik
  ujungnya. Segmen terpisah tidak disambung (tanpa join) — dua segmen
  bersudut dapat menyisakan celah kecil di sambungan; itu diterima.
- `width` tidak positif/NaN tidak menggambar apa pun.

### `Text { pos, text, color, font_size }`

- `pos` adalah sudut kiri-atas **kotak baris** teks: `pos.x` titik
  awal advance (pena) karakter pertama, `pos.y` tepi atas kotak baris
  yang tingginya sama dengan hasil pengukuran core
  (`TextMeasurer::measure(...).y` untuk string dan ukuran yang sama).
- `font_size` adalah ukuran em dalam piksel logis.
- Backend menempatkan baseline di dalam kotak baris menurut ascent
  font-nya, sehingga teks menempati kotak yang dialokasikan layout.
  Bila backend memasang `TextMeasurer`-nya sendiri, tinggi kotak baris
  yang ia laporkan harus konsisten dengan ascent/descent yang ia pakai
  saat menggambar.
- Identitas font (family, weight, style) adalah pilihan backend; core
  belum menentukannya. Teks adalah satu baris: core tidak melakukan
  wrapping. Shaping, RTL, dan glyph yang hilang adalah tanggung jawab
  backend; teks apa pun (termasuk karakter kontrol/newline) tidak boleh
  membuat backend panic. Backend resmi memakai shaping lanjutan
  cosmic-text untuk ukur dan gambar; segmentasi grapheme kursor
  adalah urusan core (`grapheme.rs`, subset praktis UAX #29 tanpa
  dependensi) dan kursor `text_input` bergerak/menghapus per
  grapheme cluster, tidak pernah berhenti di tengah cluster.

### `PushClip { rect }` / `PopClip`

Lihat butir 5.

## 5. Clipping

Clipping adalah stack yang semantiknya sudah dihitung core:

- Clip awal (sebelum `PushClip` pertama) adalah seluruh area gambar:
  rect `(0, 0)` sampai `DrawData::window_size`. Backend membatasi
  semua gambar ke area itu.
- `PushClip` membawa rect clip **efektif**: core sudah
  meng-intersect-nya dengan seluruh clip induk yang aktif. Backend
  cukup *mengganti* clip aktif dengan rect itu (mis. scissor),
  **tanpa** intersect tambahan. Rect berukuran nol berarti tidak ada
  yang terlihat sampai `PopClip` berikutnya.
- `PopClip` memulihkan clip efektif sebelumnya.
- Core menjamin pasangan `PushClip`/`PopClip` dalam `DrawData` selalu
  seimbang dan tidak pernah menutup clip awal.
- Scissor fisik adalah rect logis dikali `pixels_per_point`, dibulatkan
  dan di-clamp ke framebuffer oleh backend.

## 6. Pengukuran teks (`TextMeasurer`)

- Secara bawaan core memakai `ApproxTextMeasurer`: lebar
  `0.6 * font_size` per karakter (`0.35` untuk spasi), tinggi
  `font_size`. Deterministik, cukup untuk layout awal, **tidak akurat**
  untuk font nyata.
- Backend font memasang metrik sebenarnya sekali lewat
  `gui.set_text_measurer(measurer)` (atau `set_text_measurer_boxed`
  untuk trait object). Sejak itu semua widget memakai metrik itu;
  `gui.clear_text_measurer()` kembali ke aproksimasi.
- Backend resmi wgpu melakukannya otomatis di runner-nya
  (Tahap 3): `CosmicTextMeasurer` berbagi satu `FontSystem`
  cosmic-text yang sama dengan renderer glyphon (atlas glyph
  internal glyphon, font sistem, tanpa font bundel) dan membentuk
  buffer shaping lewat helper yang sama, sehingga lebar advance
  hasil ukur sama dengan lebar yang digambar untuk string dan
  ukuran yang sama. Tinggi kotak barisnya
  `font_size * 1.2` (`LINE_HEIGHT_SCALE`), sama dengan line height
  yang diberikan ke glyphon; baseline berada di dalam kotak itu.
  Hasil ukur di-cache per (teks, `font_size`) dengan batas 512
  entri. Bila tidak ada font sistem, measurer itu jatuh ke
  aproksimasi core untuk lebarnya (tinggi kotak baris tetap
  `font_size * 1.2`) dan tidak panic. Keluarga font adalah
  preferensi (`AppConfig::font_family`); keluarga yang tidak
  terpasang jatuh ke fallback font cosmic-text.
- Measurer disimpan sebagai trait object (`Box<dyn TextMeasurer + Send>`)
  agar tipe font backend tidak merembet menjadi parameter generik
  `FoxGui`. Closure `Fn(&str, f32) -> Vec2` juga memenuhi trait.
- Kontrak `measure(text, font_size) -> Vec2` (piksel logis):
  - `x` = advance width, sama dengan lebar yang benar-benar digambar
    backend untuk string dan ukuran yang sama (termasuk hasil shaping
    bila backend melakukan shaping).
  - `y` = tinggi kotak baris (lihat `Text` di butir 4).
- Core mensanitasi hasil measurer: lebar tidak berhingga/negatif
  menjadi `0.0`, tinggi tidak valid menjadi `font_size`. Measurer yang
  benar tidak memicu sanitasi ini.

## 7. Input dari platform

- `mouse_pos`, `window_size`: piksel logis (butir 2). Mouse di luar
  area gambar boleh dilaporkan apa adanya (termasuk negatif); core
  menangani hit-test-nya.
- **Sanitasi satu pintu**: di `begin_frame` core mensanitasi semua
  nilai numerik `Input` agar NaN/inf tidak pernah mencapai layout,
  state scroll, atau `DrawData`. Aturannya: sumbu `window_size`
  tidak berhingga/negatif menjadi `0.0`; komponen `mouse_pos` tidak
  berhingga menjadi posisi jauh di luar area; komponen
  `scroll_delta` tidak berhingga menjadi `0.0` (tidak mereset
  scroll yang sudah ada); `delta_time` tidak berhingga/negatif
  menjadi `0.0` dan di-clamp maksimal 1 detik; `pixels_per_point`
  seperti butir 2. Nilai wajar diteruskan apa adanya, dan hasil
  sanitasi itulah yang terlihat lewat `gui.input()`.
- `mouse_pressed`/`mouse_released`: event edge pada frame ini;
  `mouse_down`: keadaan ditahan saat ini. Indeks `[kiri, kanan, tengah]`.
- `scroll_delta.y` positif berarti gulir ke bawah, dalam satuan
  notch/baris roda mouse; window menggeser konten 24 piksel logis per
  satuan.
- `keys_pressed`/`keys_down`: tombol yang dikenali core (`Key`,
  `#[non_exhaustive]` — backend memetakan tombol platform ke varian
  terdekat dan mengabaikan yang tidak ada padanannya).
  `keys_pressed` berisi **satu entri per event tekan, termasuk key
  repeat**, dalam urutan event: Backspace yang dilaporkan dua kali
  dalam satu frame menghapus dua kali. Backend tidak boleh
  mendeduplikasi repeat. `keys_down` adalah himpunan tombol yang
  sedang ditahan (tiap tombol maksimal satu entri).
- `text_input`: karakter yang benar-benar diketik frame ini, sudah
  memperhitungkan layout keyboard/IME oleh platform.
- `modifiers`: keadaan Shift/Ctrl/Alt/Super frame ini
  (`Modifiers`). Backend mengisinya dari event modifier platform
  dan **tidak** melaporkan ketikan shortcut (Ctrl/Cmd+huruf)
  sebagai `text_input`; core memakai Shift untuk memperluas
  seleksi teks dan Ctrl/Super+A (`Key::A`) untuk pilih semua.
  Pengecualiannya **AltGr**: di Windows AltGr dilaporkan sebagai
  Ctrl+Alt dan menghasilkan karakter ketikan (mis. `@`, `€`,
  kurung) pada banyak layout, jadi backend **wajib** melaporkan
  karakter AltGr sebagai `text_input` dan core memperlakukannya
  sebagai teks, bukan shortcut (termasuk tidak memicu pilih
  semua).
- `delta_time`: detik sejak frame sebelumnya.
- `wants_mouse_input()` / `wants_keyboard_input()` dibaca **setelah**
  `end_frame` untuk memutuskan routing event berikutnya: bila `true`,
  backend tidak meneruskan klik/ketikan itu ke aplikasi di belakang
  GUI. `wants_mouse_input` mencakup seluruh badan window, bukan hanya
  widgetnya.
- `DrawData::mouse_cursor` adalah bentuk kursor yang **diminta core**
  frame ini (`MouseCursor`, `#[non_exhaustive]` — wildcard wajib):
  `Default`, `Text` (I-beam di atas field input teks), dan panah
  resize horizontal/vertikal/diagonal di tepi/sudut window. Backend
  platform menerapkannya ke kursor sistem setelah `end_frame`;
  bentuk yang tidak didukung boleh jatuh ke kursor bawaan.

## 8. Lifecycle frame dan guard

Urutan per frame: `begin_frame(input)` → panggil widget →
`end_frame()`. Penyalahgunaan adalah bug pemrograman aplikasi dan
**panic dengan pesan jelas di semua build** (keputusan D1 review
arsitektur; bukan hanya `debug_assert`):

- widget/layout/`push_id`/`window_end` di luar frame;
- `begin_frame` dua kali tanpa `end_frame`;
- `end_frame` tanpa frame aktif;
- `window_end` tanpa window yang terbuka;
- `pop_id`/`end_horizontal`/`end_vertical` yang tidak seimbang, atau
  arah layout yang tidak berpasangan;
- `push_id`/`begin_horizontal`/`begin_vertical` yang lupa ditutup:
  terdeteksi saat `window_end` bila terjadi di dalam window
  (termasuk window collapsed/suppressed, yang kontennya tetap
  dibangun), atau di `end_frame` bila di tingkat atas. Scope yang
  dibuka sebelum window dan ditutup sesudahnya tetap sah.

Query murni (`style`, `measure_text`, `wants_*`, `frame_count`, …)
boleh dipanggil kapan pun. `WindowBuilder`, `Button`, dan `Label`
adalah `#[must_use]`: membuangnya tanpa `begin()`/`show()`/`gui.add()`
diperingatkan compiler.

Kontrak `window(...).begin()`:

- `true`: window terbuka; gambar konten, lalu panggil `window_end()`.
  Ini termasuk window **collapsed** (Tahap 4): konten tetap dibangun
  kode aplikasi tetapi tidak digambar dan tidak interaktif, dan
  `window_end()` tetap wajib.
- `false`: window **tidak** dibuka — tidak ada layout/clip/scope ID
  yang didorong, konten tidak boleh digambar, dan `window_end()`
  **tidak boleh** dipanggil. (Belum ada jalur yang mengembalikan
  `false`; kontrak ini mengikat sejak sekarang agar collapse/close
  nanti tidak mematahkan pola resmi
  `if gui.window("X").begin() { ...; gui.window_end(); }`.)
- `show(closure)` mengembalikan `None` pada kasus `false` tanpa
  menjalankan closure.
- Window yang lupa ditutup sampai `end_frame` ditutup otomatis agar
  draw list tetap valid; itu jaring pengaman, bukan pola yang didukung.

## 9. Evolusi API yang dijanjikan aman

Agar backend tidak patah saat core tumbuh:

- `DrawCommand`, `Key`, `MouseButton` adalah `#[non_exhaustive]`
  (wildcard wajib, butir 4 dan 7).
- `Input`, `DrawData`, `DrawSummary` adalah `#[non_exhaustive]`:
  field baru dapat ditambahkan. `Input` dikonstruksi dari
  `Input::default()`/`Input::new(...)` lalu field-nya diubah;
  `DrawData` hanya diproduksi core.
- `Style`/`Colors` sengaja tetap dapat dikonstruksi dengan struct
  literal + `..Default::default()` demi ergonomi kustomisasi; menambah
  field di sana adalah breaking change yang hanya dilakukan pada
  rilis minor sebelum 1.0 dan dicatat di CHANGELOG.

## 10. Yang sengaja belum ada di kontrak ini

Texture/image, path/polygon, mesh vertex, identitas font
(family/weight), seleksi teks/clipboard/IME composition, touch/pen,
dan aksesibilitas. Semuanya direncanakan di atas kontrak ini;
penambahannya mengikuti aturan evolusi butir 9. Prototipe backend
wgpu + winit (tahap 2) adalah ujian pertama kontrak ini — temuan dari
prototipe itu dapat merevisi dokumen ini sebelum 1.0.
