//! Text from elsewhere (server lists, server answers, the profile service) as plain display text.

/// Characters never shown from foreign text: control characters, the bidi controls (U+061C,
/// U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069) and invisible characters (zero width
/// space and joiners U+200B to U+200D, line and paragraph separator U+2028 and U+2029, word
/// joiner and invisible operators U+2060 to U+2064, byte order mark U+FEFF).
pub(crate) fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Without `hidden` characters, trimmed, at most `max` characters.
pub(crate) fn plain(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !hidden(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invisible_and_direction_characters_are_hidden() {
        for c in [
            '\u{0}', '\u{1b}', '\u{7f}', '\u{85}', '\u{061C}', '\u{200B}', '\u{200C}', '\u{200D}',
            '\u{200E}', '\u{200F}', '\u{2028}', '\u{2029}', '\u{202A}', '\u{202E}', '\u{2060}',
            '\u{2063}', '\u{2066}', '\u{2069}', '\u{FEFF}',
        ] {
            assert!(hidden(c), "U+{:04X}", c as u32);
        }
        for c in [
            'a',
            ' ',
            '\u{e4}',
            '\u{a7}',
            '\u{2027}',
            '\u{202F}',
            '\u{1F40E}',
        ] {
            assert!(!hidden(c), "U+{:04X}", c as u32);
        }
        assert_eq!(plain("\u{FEFF} Ho\u{200B}me\u{2028}\u{2060} ", 64), "Home");
        assert_eq!(plain("abcdef", 3), "abc");
    }
}
