//! Conservative identifier-spoofing checks for the lexer.
//!
//! This module implements a deliberately documented subset of UTS #39:
//! common Latin/Greek/Cyrillic script mixing and high-frequency ASCII
//! confusables. It is not a complete Unicode confusables database.

use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Latin,
    Greek,
    Cyrillic,
}

fn script_of(character: char) -> Option<Script> {
    let code = character as u32;
    if character.is_ascii_alphabetic()
        || matches!(
            code,
            0x00C0..=0x024F
                | 0x1E00..=0x1EFF
                | 0x2C60..=0x2C7F
                | 0xA720..=0xA7FF
                | 0xAB30..=0xAB6F
        )
    {
        Some(Script::Latin)
    } else if matches!(code, 0x0370..=0x03FF | 0x1F00..=0x1FFF) {
        Some(Script::Greek)
    } else if matches!(
        code,
        0x0400..=0x052F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F
    ) {
        Some(Script::Cyrillic)
    } else {
        None
    }
}

/// Return true when an identifier mixes the three scripts covered by this
/// conservative profile. Common and inherited characters are ignored.
pub fn contains_mixed_latin_greek_cyrillic(identifier: &str) -> bool {
    let mut seen = [false; 3];
    for character in identifier.chars() {
        match script_of(character) {
            Some(Script::Latin) => seen[0] = true,
            Some(Script::Greek) => seen[1] = true,
            Some(Script::Cyrillic) => seen[2] = true,
            None => {}
        }
    }
    seen.into_iter().filter(|present| *present).count() > 1
}

/// Produce a conservative skeleton for common Latin/Greek/Cyrillic homoglyphs.
/// This is intentionally not advertised as the complete UTS #39 algorithm.
pub fn confusable_skeleton(identifier: &str) -> String {
    identifier
        .nfd()
        .flat_map(char::to_lowercase)
        .map(map_confusable)
        .collect()
}

fn map_confusable(character: char) -> char {
    match character {
        // Cyrillic letters commonly mistaken for ASCII.
        'а' | 'ӑ' | 'ɑ' => 'a',
        'в' => 'b',
        'с' => 'c',
        'ԁ' => 'd',
        'е' | 'ё' => 'e',
        'һ' => 'h',
        'і' => 'i',
        'ӏ' => 'l',
        'ј' => 'j',
        'к' => 'k',
        'м' => 'm',
        'ո' => 'n',
        'о' => 'o',
        'р' => 'p',
        'ѕ' => 's',
        'т' => 't',
        'у' => 'y',
        'х' => 'x',
        // Greek letters with common ASCII lookalikes.
        'α' => 'a',
        'β' => 'b',
        'ε' => 'e',
        'ι' => 'i',
        'κ' => 'k',
        'μ' => 'm',
        'ν' => 'v',
        'ο' => 'o',
        'ρ' => 'p',
        'τ' => 't',
        'υ' => 'y',
        'χ' => 'x',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{confusable_skeleton, contains_mixed_latin_greek_cyrillic};

    #[test]
    fn recognizes_mixed_script_identifiers() {
        assert!(contains_mixed_latin_greek_cyrillic("aа"));
        assert!(contains_mixed_latin_greek_cyrillic("aα"));
        assert!(!contains_mixed_latin_greek_cyrillic("раураӏ"));
        assert!(!contains_mixed_latin_greek_cyrillic("área_42"));
    }

    #[test]
    fn normalizes_common_cross_script_confusables() {
        assert_eq!(confusable_skeleton("paypal"), confusable_skeleton("раураӏ"));
        assert_eq!(confusable_skeleton("alpha"), confusable_skeleton("αlpha"));
        assert_ne!(confusable_skeleton("area"), confusable_skeleton("área"));
    }
}
