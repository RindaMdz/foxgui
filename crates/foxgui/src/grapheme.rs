//! Practical grapheme-cluster segmentation for text editing.
//!
//! This is a deliberately small, dependency-free subset of Unicode
//! UAX #29, covering the cases a single-line text field meets most
//! often: combining marks, variation selectors, emoji skin-tone
//! modifiers, ZWJ sequences, regional-indicator flag pairs, keycap
//! sequences, tag characters, Hangul Jamo sequences, and CRLF.
//!
//! It is **not** a full UAX #29 implementation: complex-script rules
//! (for example Indic conjuncts and some spacing-mark behaviour) are
//! only approximated. The core crate stays dependency-free; if exact
//! segmentation ever becomes necessary, this module is the single
//! place to replace.

/// Iterator over the byte indices of all grapheme-cluster
/// boundaries in a string, including `0` and `text.len()`.
///
/// Scanning is lazy and allocation-free: each step walks chars
/// only as far as the next boundary, so callers that stop early
/// (prev/next/snap) never pay for the rest of a long string.
pub(crate) struct Boundaries<'a> {
    chars: std::str::CharIndices<'a>,
    text_len: usize,
    prev: Option<char>,
    /// Consecutive regional indicators ending at `prev`.
    regional_run: usize,
    started: bool,
    finished: bool,
}

/// The grapheme-cluster boundaries of `text`, in increasing
/// order. See [`Boundaries`].
pub(crate) fn boundaries(text: &str) -> Boundaries<'_> {
    Boundaries {
        chars: text.char_indices(),
        text_len: text.len(),
        prev: None,
        regional_run: 0,
        started: false,
        finished: false,
    }
}

/// Fills `out` with the boundaries of `text`, reusing its
/// capacity. For callers that need random access (binary search)
/// without allocating on every call.
pub(crate) fn boundaries_into(text: &str, out: &mut Vec<usize>) {
    out.clear();
    out.extend(boundaries(text));
}

impl Iterator for Boundaries<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.finished {
            return None;
        }
        if !self.started {
            self.started = true;
            return Some(0);
        }
        for (index, ch) in &mut self.chars {
            let brk = self
                .prev
                .is_some_and(|prev| is_break(prev, ch, self.regional_run));
            if is_regional_indicator(ch) {
                self.regional_run += 1;
            } else {
                self.regional_run = 0;
            }
            self.prev = Some(ch);
            if brk {
                return Some(index);
            }
        }
        self.finished = true;
        // The final boundary; empty text already yielded its only
        // boundary (`0`) above.
        (self.text_len > 0).then_some(self.text_len)
    }
}

/// The boundary strictly before `index` (0 if there is none).
/// `index` is first snapped down to a char boundary.
pub(crate) fn prev_boundary(text: &str, index: usize) -> usize {
    let index = clamp_char_boundary(text, index.min(text.len()));
    let mut prev = 0;
    for boundary in boundaries(text) {
        if boundary >= index {
            break;
        }
        prev = boundary;
    }
    prev
}

/// The boundary strictly after `index` (`text.len()` if none).
pub(crate) fn next_boundary(text: &str, index: usize) -> usize {
    let index = clamp_char_boundary(text, index.min(text.len()));
    boundaries(text).find(|&b| b > index).unwrap_or(text.len())
}

/// Snaps `index` to the nearest cluster boundary (ties go left),
/// never landing inside a cluster.
pub(crate) fn snap_to_boundary(text: &str, index: usize) -> usize {
    let index = clamp_char_boundary(text, index.min(text.len()));
    let mut best: usize = 0;
    for boundary in boundaries(text) {
        if boundary.abs_diff(index) < best.abs_diff(index) {
            best = boundary;
        }
        // Boundaries only move away from `index` past this point.
        if boundary > index {
            break;
        }
    }
    best
}

fn clamp_char_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Should a cluster break occur between `prev` and `ch`?
/// `regional_run` counts consecutive regional indicators ending at
/// `prev` (including it).
fn is_break(prev: char, ch: char, regional_run: usize) -> bool {
    // CRLF is one cluster; other controls break on both sides.
    if prev == '\r' && ch == '\n' {
        return false;
    }
    if prev.is_control() || ch.is_control() {
        return true;
    }
    // No break before extenders: combining marks, variation
    // selectors, skin-tone modifiers, keycap, tags, ZWJ itself.
    if is_extend(ch) {
        return false;
    }
    // No break after a ZWJ (emoji family/profession sequences).
    if prev == '\u{200D}' {
        return false;
    }
    // Regional indicators pair up into flags.
    if is_regional_indicator(prev) && is_regional_indicator(ch) {
        return regional_run % 2 == 0;
    }
    // Hangul Jamo: L x (L|V|LV|LVT), (LV|V) x (V|T), (LVT|T) x T.
    if hangul_no_break(prev, ch) {
        return false;
    }
    true
}

fn is_regional_indicator(ch: char) -> bool {
    matches!(ch, '\u{1F1E6}'..='\u{1F1FF}')
}

fn is_extend(ch: char) -> bool {
    let c = ch as u32;
    matches!(c,
        0x200D              // zero-width joiner
        | 0xFE00..=0xFE0F   // variation selectors
        | 0xE0100..=0xE01EF // variation selectors supplement
        | 0x1F3FB..=0x1F3FF // emoji skin-tone modifiers
        | 0xE0020..=0xE007F // tag characters (subdivision flags)
        | 0x20E3            // combining enclosing keycap
    ) || is_combining_mark(c)
}

/// Common combining-mark ranges (general categories Mn/Me and the
/// most frequent Mc spacing marks). Curated subset, not exhaustive.
fn is_combining_mark(c: u32) -> bool {
    matches!(c,
        0x0300..=0x036F   // Combining Diacritical Marks
        | 0x0483..=0x0489 // Cyrillic combining
        | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C7 // Hebrew
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 // Arabic
        | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x0711 | 0x0730..=0x074A | 0x07A6..=0x07B0 | 0x07EB..=0x07F3
        | 0x0816..=0x0819 | 0x081B..=0x0823 | 0x0825..=0x0827 | 0x0829..=0x082D
        | 0x0859..=0x085B | 0x08E3..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F
        | 0x0951..=0x0957 | 0x0962..=0x0963 // Devanagari
        | 0x0981..=0x0983 | 0x09BC | 0x09BE..=0x09C4 | 0x09C7..=0x09C8
        | 0x09CB..=0x09CD | 0x09D7 | 0x09E2..=0x09E3 // Bengali
        | 0x0A01..=0x0A03 | 0x0A3C | 0x0A3E..=0x0A42 | 0x0A47..=0x0A48
        | 0x0A4B..=0x0A4D | 0x0A51 | 0x0A70..=0x0A71 | 0x0A75 // Gurmukhi
        | 0x0A81..=0x0A83 | 0x0ABC | 0x0ABE..=0x0AC5 | 0x0AC7..=0x0AC9
        | 0x0ACB..=0x0ACD | 0x0AE2..=0x0AE3 // Gujarati
        | 0x0B01..=0x0B03 | 0x0B3C | 0x0B3E..=0x0B44 | 0x0B47..=0x0B48
        | 0x0B4B..=0x0B4D | 0x0B56..=0x0B57 | 0x0B62..=0x0B63 // Oriya
        | 0x0B82 | 0x0BBE..=0x0BC2 | 0x0BC6..=0x0BC8 | 0x0BCA..=0x0BCD | 0x0BD7 // Tamil
        | 0x0C00..=0x0C04 | 0x0C3E..=0x0C44 | 0x0C46..=0x0C48
        | 0x0C4A..=0x0C4D | 0x0C55..=0x0C56 | 0x0C62..=0x0C63 // Telugu
        | 0x0C81..=0x0C83 | 0x0CBC | 0x0CBE..=0x0CC4 | 0x0CC6..=0x0CC8
        | 0x0CCA..=0x0CCD | 0x0CD5..=0x0CD6 | 0x0CE2..=0x0CE3 // Kannada
        | 0x0D01..=0x0D03 | 0x0D3E..=0x0D44 | 0x0D46..=0x0D48
        | 0x0D4A..=0x0D4D | 0x0D57 | 0x0D62..=0x0D63 // Malayalam
        | 0x0DCA | 0x0DCF..=0x0DD4 | 0x0DD6 | 0x0DD8..=0x0DDF | 0x0DF2..=0x0DF3 // Sinhala
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E // Thai
        | 0x0EB1 | 0x0EB4..=0x0EB9 | 0x0EBB..=0x0EBC | 0x0EC8..=0x0ECD // Lao
        | 0x0F18..=0x0F19 | 0x0F35 | 0x0F37 | 0x0F39 | 0x0F3E..=0x0F3F
        | 0x0F71..=0x0F84 | 0x0F86..=0x0F87 | 0x0F8D..=0x0F97
        | 0x0F99..=0x0FBC | 0x0FC6 // Tibetan
        | 0x102B..=0x103E | 0x1056..=0x1059 | 0x105E..=0x1060
        | 0x1062..=0x1064 | 0x1067..=0x106D | 0x1071..=0x1074 | 0x1082..=0x108D | 0x109D // Myanmar
        | 0x135D..=0x135F // Ethiopic
        | 0x1712..=0x1714 | 0x1732..=0x1734 | 0x1752..=0x1753 | 0x1772..=0x1773 // Philippine
        | 0x17B4..=0x17D3 | 0x17DD // Khmer
        | 0x180B..=0x180E | 0x18A9 // Mongolian
        | 0x1920..=0x192B | 0x1930..=0x193B // Limbu
        | 0x1A17..=0x1A1B | 0x1A55..=0x1A5E | 0x1A60..=0x1A7C | 0x1A7F // Buginese/Tai Tham
        | 0x1AB0..=0x1ABE // Combining Diacritical Marks Extended
        | 0x1B00..=0x1B04 | 0x1B34..=0x1B44 // Balinese
        | 0x1B80..=0x1B82 | 0x1BA1..=0x1BAD // Sundanese
        | 0x1BE6..=0x1BF3 // Batak
        | 0x1C24..=0x1C37 // Lepcha
        | 0x1CD0..=0x1CF9 // Vedic extensions
        | 0x1DC0..=0x1DFF // Combining Diacritical Marks Supplement
        | 0x200C          // zero-width non-joiner
        | 0x20D0..=0x20F0 // Combining Marks for Symbols (incl. keycap)
        | 0x2CEF..=0x2CF1 | 0x2D7F
        | 0x2DE0..=0x2DFF // Cyrillic Extended-A combining
        | 0x302A..=0x302F | 0x3099..=0x309A // ideographic / kana voicing
        | 0xA66F..=0xA672 | 0xA674..=0xA67D | 0xA69E..=0xA69F
        | 0xA6F0..=0xA6F1 | 0xA802 | 0xA806 | 0xA80B | 0xA825..=0xA826 // Syloti etc.
        | 0xA8C4 | 0xA8E0..=0xA8F1 // Devanagari Extended
        | 0xA926..=0xA92D | 0xA947..=0xA951 | 0xA980..=0xA982 | 0xA9B3
        | 0xA9B6..=0xA9B9 | 0xA9BC | 0xA9E5 | 0xAA29..=0xAA2E | 0xAA31..=0xAA32
        | 0xAA35..=0xAA36 | 0xAA43 | 0xAA4C | 0xAA7C // Kayah / Rejang / Cham
        | 0xAAB0 | 0xAAB2..=0xAAB4 | 0xAAB7..=0xAAB8 | 0xAABE..=0xAABF
        | 0xAAC1 | 0xAAEC..=0xAAED | 0xAAF6 // Tai Viet / Meetei
        | 0xABE5..=0xABEA | 0xABEC..=0xABED
        | 0xFB1E
        | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F // half marks
        | 0x101FD | 0x102E0 | 0x10376..=0x1037A | 0x10A01..=0x10A0F
        | 0x10A38..=0x10A3F | 0x10AE5..=0x10AE6
        | 0x11001 | 0x11038..=0x11046 | 0x11070..=0x11074 // Brahmi
        | 0x11100..=0x11102 | 0x11127..=0x11134 | 0x11173 | 0x11180..=0x11182
        | 0x111B3..=0x111C0 | 0x111C2..=0x111C8 | 0x111CC // Chakma/Sharada/Takri
        | 0x1122C..=0x11234 | 0x112DF | 0x112E3..=0x112EA // Khojki/Khudawadi
        | 0x11300..=0x11303 | 0x1133C | 0x1133E..=0x11344 | 0x11347..=0x11348
        | 0x1134B..=0x1134D | 0x11357 | 0x11362..=0x11363 // Grantha
        | 0x11438..=0x11446 | 0x114B1..=0x114C3 // Newa/Tirhuta
        | 0x115B0..=0x115C0 | 0x115DC..=0x115DD // Siddham
        | 0x11630..=0x11640 | 0x116AB..=0x116B7 // Modi/Takri
        | 0x1171D..=0x1172B
        | 0x11C30..=0x11C3F | 0x11C92..=0x11CA7 | 0x11CAA..=0x11CB6 // Bhaiksuki/Marchen
        | 0x16AF0..=0x16AF4 | 0x16B30..=0x16B36 // Bassa Vah / Pahaw Hmong
        | 0x16F8F..=0x16F92
        | 0x1BC9D..=0x1BC9E
        | 0x1D165..=0x1D169 | 0x1D16D..=0x1D172 | 0x1D17B..=0x1D182
        | 0x1D185..=0x1D18B | 0x1D1AA..=0x1D1AD | 0x1D242..=0x1D244 // musical
        | 0x1DA00..=0x1DA36 | 0x1DA3B..=0x1DA6C | 0x1DA75 | 0x1DA84
        | 0x1DA9B..=0x1DA9F | 0x1DAA1..=0x1DAAF // Sutton SignWriting
        | 0x1E000..=0x1E006 | 0x1E008..=0x1E018 | 0x1E01B..=0x1E021
        | 0x1E023..=0x1E024 | 0x1E026..=0x1E02A // Glagolitic supplement
        | 0x1E130..=0x1E136 // Nyiakeng Puachue Hmong
        | 0x1E2AE // Wancho
        | 0x1E8D0..=0x1E8D6 // Mende Kikakui
        | 0x1E944..=0x1E94A // Adlam
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Hangul {
    L,
    V,
    T,
    Lv,
    Lvt,
    Other,
}

fn hangul_class(ch: char) -> Hangul {
    let c = ch as u32;
    match c {
        0x1100..=0x115F | 0xA960..=0xA97C => Hangul::L,
        0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => Hangul::V,
        0x11A8..=0x11FF | 0xD7FB..=0xD7FF => Hangul::T,
        0xAC00..=0xD7A3 => {
            if (c - 0xAC00) % 28 == 0 {
                Hangul::Lv
            } else {
                Hangul::Lvt
            }
        }
        _ => Hangul::Other,
    }
}

fn hangul_no_break(prev: char, ch: char) -> bool {
    use Hangul::*;
    matches!(
        (hangul_class(prev), hangul_class(ch)),
        (L, L | V | Lv | Lvt) | (Lv | V, V | T) | (Lvt | T, T)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clusters(text: &str) -> Vec<&str> {
        let bounds: Vec<usize> = boundaries(text).collect();
        bounds.windows(2).map(|w| &text[w[0]..w[1]]).collect()
    }

    #[test]
    fn empty_and_ascii() {
        assert_eq!(boundaries("").collect::<Vec<_>>(), vec![0]);
        assert_eq!(boundaries("abc").collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert_eq!(clusters("abc"), vec!["a", "b", "c"]);
    }

    #[test]
    fn boundaries_into_reuses_and_matches_iterator() {
        let text = "a🇮🇩e\u{301}b";
        let mut out = vec![usize::MAX; 3];
        boundaries_into(text, &mut out);
        assert_eq!(out, boundaries(text).collect::<Vec<_>>());
        boundaries_into("", &mut out);
        assert_eq!(out, vec![0]);
    }

    #[test]
    fn combining_accent_is_one_cluster() {
        assert_eq!(clusters("e\u{301}"), vec!["e\u{301}"]);
        assert_eq!(clusters("cafe\u{301}"), vec!["c", "a", "f", "e\u{301}"]);
    }

    #[test]
    fn zwj_family_is_one_cluster() {
        let family = "👨\u{200D}👩\u{200D}👧";
        assert_eq!(clusters(family), vec![family]);
    }

    #[test]
    fn flag_pairs() {
        assert_eq!(clusters("🇮🇩"), vec!["🇮🇩"]);
        assert_eq!(clusters("🇮🇩🇯🇵"), vec!["🇮🇩", "🇯🇵"]);
    }

    #[test]
    fn skin_tone_and_variation_selector() {
        assert_eq!(clusters("👍🏽"), vec!["👍🏽"]);
        assert_eq!(clusters("❤️"), vec!["❤️"]);
    }

    #[test]
    fn keycap_sequence() {
        assert_eq!(clusters("1️⃣"), vec!["1️⃣"]);
    }

    #[test]
    fn crlf_is_one_cluster() {
        assert_eq!(clusters("a\r\nb"), vec!["a", "\r\n", "b"]);
    }

    #[test]
    fn prev_next_and_snap() {
        let text = "a🇮🇩b";
        let flag_end = 1 + "🇮🇩".len();
        assert_eq!(next_boundary(text, 1), flag_end);
        assert_eq!(prev_boundary(text, flag_end), 1);
        // Inside the flag snaps to a boundary, never the middle.
        assert_eq!(snap_to_boundary(text, 3), 1);
        assert_eq!(prev_boundary(text, 0), 0);
        assert_eq!(next_boundary(text, text.len()), text.len());
    }
}
