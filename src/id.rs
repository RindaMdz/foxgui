//! Sistem identitas widget.
//!
//! Setiap widget interaktif membutuhkan [`Id`] yang stabil antar-frame agar
//! state internal (hover, aktif, fokus, posisi kursor teks, posisi window)
//! bisa dikaitkan ke widget yang sama. Id diturunkan dengan hash
//! deterministik (FNV-1a) dari label widget dan *ID stack* saat ini
//! (mis. window atau [`crate::FoxGui::push_id`]).
//!
//! ## Label tampilan vs identitas: `##`
//!
//! Label boleh mengandung pemisah `##`. Bagian sebelum `##` adalah teks
//! yang ditampilkan, bagian sesudahnya adalah identitas:
//!
//! - `"Simpan##tombol_simpan"` ditampilkan sebagai `Simpan`.
//! - Dua widget berlabel `"Simpan##a"` dan `"Simpan##b"` tampil sama
//!   tetapi memiliki Id berbeda.
//! - `"##hanya_id"` tidak menampilkan teks apa pun.

/// Identitas stabil sebuah widget. Dibandingkan dengan kesetaraan saja;
/// nilai mentahnya tidak bermakna bagi pengguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    /// Id akar yang menjadi dasar ID stack setiap frame.
    pub(crate) const ROOT: Self = Self(0xCBF2_9CE4_8422_2325);

    /// Menurunkan Id baru dari Id induk dan sebuah string identitas.
    pub fn derive(parent: Id, identity: &str) -> Self {
        Self(hash_bytes(parent.0, identity.as_bytes()))
    }

    /// Menurunkan Id baru dari Id induk dan sebuah indeks (mis. item list).
    pub fn derive_index(parent: Id, index: usize) -> Self {
        Self(hash_bytes(parent.0, &index.to_le_bytes()))
    }
}

/// Hash FNV-1a 64-bit: sederhana, deterministik, tanpa dependensi.
/// Cukup untuk identitas widget; bukan untuk keperluan kriptografi.
fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    let mut hash = seed;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    // Hindari Id nol agar mudah dikenali saat debugging.
    if hash == 0 {
        PRIME
    } else {
        hash
    }
}

/// Memisahkan label menjadi `(teks_tampilan, identitas)`.
///
/// Tanpa `##`, teks tampilan dan identitas sama-sama seluruh label.
/// Dengan `##`, identitas adalah bagian sesudah pemisah pertama.
pub fn split_label(label: &str) -> (&str, &str) {
    match label.find("##") {
        Some(index) => (&label[..index], &label[index + 2..]),
        None => (label, label),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_label_without_separator() {
        assert_eq!(split_label("Simpan"), ("Simpan", "Simpan"));
    }

    #[test]
    fn split_label_with_separator() {
        assert_eq!(split_label("Simpan##a"), ("Simpan", "a"));
        assert_eq!(split_label("##hanya_id"), ("", "hanya_id"));
    }

    #[test]
    fn same_display_different_identity_gives_different_id() {
        let a = Id::derive(Id::ROOT, split_label("Simpan##a").1);
        let b = Id::derive(Id::ROOT, split_label("Simpan##b").1);
        assert_ne!(a, b);
    }

    #[test]
    fn id_is_deterministic_and_parent_sensitive() {
        let a = Id::derive(Id::ROOT, "tombol");
        assert_eq!(a, Id::derive(Id::ROOT, "tombol"));
        let other_parent = Id::derive(Id::ROOT, "window_lain");
        assert_ne!(a, Id::derive(other_parent, "tombol"));
    }
}
