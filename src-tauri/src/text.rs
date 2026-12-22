//! Text compared whatever its case and accents: the same title or artist is not written the same
//! way everywhere ("Deja Vu", "Déjà Vu").

use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};

/// Lowercase without accents, for comparisons only. Removes the marks of the Latin, Greek and
/// Cyrillic letters (U+0300 to U+036F); the others stay, since they make another letter: "が" is
/// not "か". Recomposed at the end, so that a Hangul syllable stays one character.
pub fn fold(text: &str) -> String {
    let bare = DecomposingNormalizerBorrowed::new_nfd()
        .normalize_iter(text.chars().flat_map(char::to_lowercase))
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    let mut out = String::with_capacity(text.len());
    for c in ComposingNormalizerBorrowed::new_nfc().normalize_iter(bare) {
        // Letters that Unicode does not decompose.
        match c {
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' => out.push('d'),
            'ı' => out.push('i'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// Words alone, one space apart: no punctuation, apostrophes removed ("don't" = "dont").
pub fn words(text: &str) -> String {
    text.replace(['\'', '\u{2019}'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{fold, words};

    #[test]
    fn words_without_punctuation() {
        assert_eq!(words("  Don't stop, (me) – now!"), "Dont stop me now");
        assert_eq!(words("Don’t"), "Dont");
        assert_eq!(words("…"), "");
    }

    #[test]
    fn accents_and_case_go() {
        for (text, folded) in [
            ("Déjà Vu", "deja vu"),
            ("BEYONCÉ", "beyonce"),
            ("Sigur Rós", "sigur ros"),
            ("MØ", "mo"),
            ("Łona", "lona"),
            ("Cœur de pirate", "coeur de pirate"),
            ("Mötley Crüe", "motley crue"),
            ("Trịnh Công Sơn", "trinh cong son"),
            ("İstanbul", "istanbul"),
            ("Groß", "gross"),
            // Accent written as a separate character.
            ("De\u{301}ja\u{300}", "deja"),
            ("Αθήνα", "αθηνα"),
            ("Ёлка", "елка"),
        ] {
            assert_eq!(fold(text), folded, "{text}");
        }
    }

    #[test]
    fn marks_that_make_another_letter_stay() {
        for text in ["が", "ぱ", "ガラス", "한국", "각", "नमस्ते", "愛"] {
            assert_eq!(fold(text), text);
        }
        assert_eq!(fold("か\u{3099}"), "が");
    }
}
