# Berkontribusi ke FoxGui

Terima kasih sudah tertarik berkontribusi! FoxGui adalah project
open-source yang tumbuh bertahap; kontribusi kecil yang rapi sangat
dihargai.

## Memulai

1. Fork repository dan buat branch dari `main`.
2. Pastikan Rust stable terpasang (MSRV 1.70).
3. Jalankan test sebelum dan sesudah perubahan Anda:

   ```bash
   cargo test --workspace
   cargo run -p foxgui --example hello_world
   ```

## Standar kode

Sebelum membuka pull request, pastikan semuanya bersih:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Prinsip yang dijaga project ini:

- **Core tanpa dependensi eksternal** dan tanpa `unsafe`
  (`#![forbid(unsafe_code)]`). Backend hidup di crate terpisah.
- **Tanpa global state.** State GUI dimiliki instance `FoxGui`.
- **API publik minimal tetapi ekspresif**, idiomatis Rust, dan
  terdokumentasi (doc comment berbahasa Indonesia, identifier Inggris).
- **Readability di atas optimasi prematur.** Hindari abstraksi yang
  belum dibutuhkan.
- Desain orisinal: jangan menyalin kode atau API library GUI lain.

## Menambah widget

1. Buat file baru di `src/widgets/` dan daftarkan di `src/widgets/mod.rs`.
2. Widget adalah method pada `FoxGui` yang: menghitung ukuran,
   mengalokasikan area (`self.allocate(...)`), memproses input
   (`self.interact(id, rect)`), mencatat draw command, dan
   mengembalikan `Response`. Lihat `button.rs` sebagai contoh terkecil.
3. Nilai widget dimiliki aplikasi (parameter `&mut`), bukan library.
4. Tambahkan integration test simulasi frame di `tests/`.

## Pull request

- Jelaskan *mengapa* perubahan ini, bukan hanya *apa*.
- Satu PR satu topik; perubahan besar sebaiknya didiskusikan dulu lewat issue.
- Perbarui `CHANGELOG.md` pada bagian `Unreleased` untuk perubahan
  yang terlihat pengguna.
- Semua kontributor mengikuti [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
