//! Pseudo-localization transform for [`crate::PSEUDO_LOCALE`].
//!
//! Output is bracketed so truncation is visible, accented so hard-coded
//! (untransformed) English stands out, and padded by about 40% to surface
//! layouts that cannot grow. Digits, punctuation and whitespace are kept so
//! numbers and paths stay readable.

/// Accented look-alike for an ASCII letter.
fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'c' => 'ç',
        'e' => 'é',
        'i' => 'í',
        'n' => 'ñ',
        'o' => 'ö',
        'u' => 'ü',
        'y' => 'ý',
        'A' => 'Å',
        'C' => 'Ç',
        'E' => 'É',
        'I' => 'Î',
        'N' => 'Ñ',
        'O' => 'Ö',
        'U' => 'Û',
        'Y' => 'Ý',
        other => other,
    }
}

/// Transform a formatted message.
pub fn transform(s: &str) -> String {
    let letters = s.chars().filter(char::is_ascii_alphabetic).count();
    let padding = (letters * 2).div_ceil(5); // ~40% of the letters
    let mut out = String::with_capacity(s.len() * 2 + padding + 2);
    out.push('[');
    out.extend(s.chars().map(accent));
    if padding > 0 {
        out.push(' ');
        out.extend(std::iter::repeat_n('~', padding));
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_accents_and_pads() {
        assert_eq!(transform("Open 3 files"), "[Öpéñ 3 fílés ~~~~]");
        assert_eq!(transform(""), "[]");
        assert_eq!(transform("42%"), "[42%]");
    }
}
