## Ringkasan

<!-- Jelaskan mengapa perubahan ini, bukan hanya apa. -->

## Checklist

- [ ] `cargo fmt --check` bersih
- [ ] `cargo clippy --all-targets -- -D warnings` bersih
- [ ] `cargo test` lulus (termasuk test baru untuk perilaku baru)
- [ ] Dokumentasi diperbarui bila API publik berubah
- [ ] `CHANGELOG.md` bagian Unreleased diperbarui bila terlihat pengguna
- [ ] Core tetap tanpa dependensi eksternal, tanpa `unsafe`, tanpa global state
