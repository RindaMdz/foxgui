//! The widget identity system.
//!
//! Every interactive widget needs an [`Id`] that is stable across frames so
//! internal state (hover, active, focus, text cursor position, window position)
//! can be tied to the same widget. Ids are derived with a deterministic
//! hash (FNV-1a) from the widget label and the current *ID stack*
//! (e.g. a window or [`crate::FoxGui::push_id`]).
//!
//! ## Display label vs identity: `##`
//!
//! A label may contain a `##` separator. The part before `##` is the
//! displayed text, the part after it is the identity:
//!
//! - `"Simpan##tombol_simpan"` is displayed as `Simpan`.
//! - Two widgets labeled `"Simpan##a"` and `"Simpan##b"` look the same
//!   but have different Ids.
//! - `"##hanya_id"` displays no text at all.
//!
//! ## Duplicate Ids
//!
//! Two interactive widgets (button, checkbox, slider, text input,
//! window) with the same Id in one frame would silently share
//! hover/active/focus and persistent state, so building the second
//! one panics with a message naming the label. Give each widget a
//! distinct identity with a `##unique` suffix, an ID scope
//! ([`crate::FoxGui::push_id`]/[`crate::FoxGui::with_id`]), or
//! [`crate::FoxGui::with_id_index`] for list items. The same label
//! in different scopes (for example in two differently titled
//! windows) has different Ids and is fine. Non-interactive widgets
//! (label, separator) may repeat freely.

/// A widget's stable identity. Compared by equality only;
/// its raw value has no meaning to users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    /// The root Id that forms the base of each frame's ID stack.
    pub(crate) const ROOT: Self = Self(0xCBF2_9CE4_8422_2325);

    /// Derive a new Id from a parent Id and an identity string.
    pub fn derive(parent: Id, identity: &str) -> Self {
        Self(hash_bytes(parent.0, identity.as_bytes()))
    }

    /// Derive a new Id from a parent Id and an index (e.g. a list item).
    pub fn derive_index(parent: Id, index: usize) -> Self {
        Self(hash_bytes(parent.0, &index.to_le_bytes()))
    }
}

/// 64-bit FNV-1a hash: simple, deterministic, dependency-free.
/// Good enough for widget identity; not for cryptographic purposes.
fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    let mut hash = seed;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    // Avoid a zero Id so it is easy to spot while debugging.
    if hash == 0 {
        PRIME
    } else {
        hash
    }
}

/// Split a label into `(display_text, identity)`.
///
/// Without `##`, the display text and identity are both the whole label.
/// With `##`, the identity is the part after the first separator.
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
