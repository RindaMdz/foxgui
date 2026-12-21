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
//! - `"Save##save_button"` is displayed as `Save`.
//! - Two widgets labeled `"Save##a"` and `"Save##b"` look the same
//!   but have different Ids.
//! - `"##only_id"` displays no text at all.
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
/// its raw value has no meaning to users and cannot be forged
/// from outside the crate — obtain Ids from
/// [`crate::FoxGui::make_id`] or from a [`crate::Response`].
///
/// Ids are derived from the widget label and the current ID stack
/// (window, [`crate::FoxGui::push_id`] scope, ...). A label may
/// contain a `##` separator: the part before it is displayed, the
/// part after it is the identity — `"Save##a"` and `"Save##b"` look
/// the same but have different Ids, and `"##only_id"` displays no
/// text. Two interactive widgets with the same Id in one frame
/// would silently share state, so building the second one panics;
/// give each a distinct identity with a `##unique` suffix, an ID
/// scope, or [`crate::FoxGui::with_id_index`] for list items. The
/// same label in different scopes is fine, and non-interactive
/// widgets (label, separator) may repeat freely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub(crate) u64);

impl Id {
    /// The root Id that forms the base of each frame's ID stack.
    pub(crate) const ROOT: Self = Self(0xCBF2_9CE4_8422_2325);

    /// The raw hash value, for debugging and logging only.
    /// It is not a stable serialization format.
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Derive a new Id from a parent Id and an identity string.
    pub fn derive(parent: Id, identity: &str) -> Self {
        Self(hash_bytes(parent.0, identity.as_bytes()))
    }

    /// Derive a new Id from a parent Id and an index (e.g. a list item).
    pub fn derive_index(parent: Id, index: usize) -> Self {
        Self(hash_bytes(parent.0, &index.to_le_bytes()))
    }
}

/// Identity hasher for maps/sets keyed by [`Id`]: an `Id` is
/// already an FNV-1a hash of its label and scope, so hashing it
/// again with the default SipHash would only burn cycles per
/// widget per frame. Ids come from application-supplied labels,
/// not from untrusted network input, so hash-flooding resistance
/// is not needed here.
#[derive(Default)]
pub(crate) struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        // Fallback for non-`u64` writes (the derived `Hash` for
        // `Id` only calls `write_u64`): fold bytes in with the
        // same FNV-1a step used to derive Ids.
        let mut hash = if self.0 == 0 { Id::ROOT.0 } else { self.0 };
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
        self.0 = hash;
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

/// `HashMap` keyed by [`Id`] with the identity hasher.
pub(crate) type IdMap<V> =
    std::collections::HashMap<Id, V, std::hash::BuildHasherDefault<IdHasher>>;
/// `HashSet` of [`Id`]s with the identity hasher.
pub(crate) type IdSet = std::collections::HashSet<Id, std::hash::BuildHasherDefault<IdHasher>>;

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
        assert_eq!(split_label("Save"), ("Save", "Save"));
    }

    #[test]
    fn split_label_with_separator() {
        assert_eq!(split_label("Save##a"), ("Save", "a"));
        assert_eq!(split_label("##only_id"), ("", "only_id"));
    }

    #[test]
    fn same_display_different_identity_gives_different_id() {
        let a = Id::derive(Id::ROOT, split_label("Save##a").1);
        let b = Id::derive(Id::ROOT, split_label("Save##b").1);
        assert_ne!(a, b);
    }

    #[test]
    fn id_is_deterministic_and_parent_sensitive() {
        let a = Id::derive(Id::ROOT, "button");
        assert_eq!(a, Id::derive(Id::ROOT, "button"));
        let other_parent = Id::derive(Id::ROOT, "other_window");
        assert_ne!(a, Id::derive(other_parent, "button"));
    }
}
