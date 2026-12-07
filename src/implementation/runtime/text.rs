use super::*;

pub(super) struct TextBounds {
    pub(super) end: usize,
    pub(super) byte_begin: usize,
    pub(super) byte_end: usize,
}

pub(super) fn substring_bounds(
    source: &str,
    start: usize,
    criterion: Value,
) -> Result<TextBounds, RuntimeError> {
    let (begin, byte_begin) = source
        .char_indices()
        .enumerate()
        .nth(start.saturating_sub(1))
        .map(|(index, (byte_index, _))| (index, byte_index))
        .unwrap_or_else(|| (source.chars().count(), source.len()));
    let suffix = &source[byte_begin..];
    let (end, byte_end) = match criterion {
        Value::Real(length) => {
            let length = as_integer(Value::Real(length))?;
            if length < 0 {
                return Err(fail("longueur de sous-chaîne négative"));
            }
            let mut end = begin;
            let mut byte_end = byte_begin;
            for (offset, (relative_byte, character)) in suffix.char_indices().enumerate() {
                if offset == length as usize {
                    byte_end = byte_begin + relative_byte;
                    break;
                }
                end = end.saturating_add(1);
                byte_end = byte_begin + relative_byte + character.len_utf8();
            }
            (end, byte_end)
        }
        Value::Text(delimiters) => {
            let mut end = begin;
            let mut byte_end = byte_begin;
            for (relative_byte, character) in suffix.char_indices() {
                if delimiters.contains(character) {
                    break;
                }
                end = end.saturating_add(1);
                byte_end = byte_begin + relative_byte + character.len_utf8();
            }
            (end, byte_end)
        }
        _ => {
            return Err(fail(
                "le critère de sous-chaîne doit être un nombre ou une chaîne",
            ));
        }
    };
    Ok(TextBounds {
        end,
        byte_begin,
        byte_end,
    })
}

pub(super) fn letter_sequence_bounds(source: &str, start: usize) -> TextBounds {
    let search_start = start.saturating_sub(1);
    let mut bounds = TextBounds {
        end: 0,
        byte_begin: source.len(),
        byte_end: source.len(),
    };
    let mut found = false;
    let mut character_count = 0;

    for (index, (byte_index, character)) in source.char_indices().enumerate() {
        character_count = index + 1;
        if index < search_start {
            continue;
        }
        if !found {
            if character.is_alphabetic() {
                found = true;
                bounds.byte_begin = byte_index;
                bounds.end = index + 1;
                bounds.byte_end = byte_index + character.len_utf8();
            }
        } else if character.is_alphabetic() {
            bounds.end = index + 1;
            bounds.byte_end = byte_index + character.len_utf8();
        } else {
            break;
        }
    }

    if !found {
        bounds.end = character_count;
    }
    bounds
}

pub(super) fn find_text_position(text: &str, needle: &str, start: usize) -> usize {
    if start == 0 {
        return 0;
    }

    let byte_start = match text.char_indices().nth(start - 1) {
        Some((byte_index, _)) => byte_index,
        None => {
            return if needle.is_empty() && start == text.chars().count().saturating_add(1) {
                start
            } else {
                0
            };
        }
    };
    let suffix = &text[byte_start..];
    suffix
        .find(needle)
        .map(|byte_index| start + suffix[..byte_index].chars().count())
        .unwrap_or(0)
}

pub(super) fn parse_numeric_prefix(text: &str, start: usize) -> Result<(f64, usize), RuntimeError> {
    let byte_start = text
        .char_indices()
        .nth(start - 1)
        .map(|(byte_index, _)| byte_index)
        .unwrap_or(text.len());
    let suffix = &text[byte_start..];
    let bytes = suffix.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end += 1;
    }

    let mut digits = 0;
    while bytes.get(end).is_some_and(|byte| byte.is_ascii_digit()) {
        end += 1;
        digits += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(|byte| byte.is_ascii_digit()) {
            end += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return Err(fail("CNB n'a trouvé aucun nombre"));
    }

    let value = suffix[..end]
        .parse()
        .map_err(|_| fail("nombre incorrect dans CNB"))?;
    Ok((value, start + end))
}

pub(super) fn skip_text_position(text: &str, start: usize, skipped: Option<&str>) -> usize {
    let start_index = start.saturating_sub(1);
    let mut character_count = 0;
    for (index, character) in text.chars().enumerate() {
        character_count = index + 1;
        if index >= start_index
            && match skipped {
                Some(characters) => !characters.contains(character),
                None => !character.is_alphabetic(),
            }
        {
            return index + 1;
        }
    }
    character_count.saturating_add(1)
}

#[cfg(test)]
mod memory_optimization_tests {
    use super::{
        Value, find_text_position, letter_sequence_bounds, parse_numeric_prefix,
        skip_text_position, substring_bounds,
    };

    #[test]
    fn position_search_keeps_unicode_and_empty_search_positions() {
        let text = "café café";

        assert_eq!(find_text_position(text, "é", 1), 4);
        assert_eq!(find_text_position(text, "é", 6), 9);
        assert_eq!(find_text_position(text, "", 10), 10);
        assert_eq!(find_text_position(text, "", 11), 0);
        assert_eq!(find_text_position(text, "z", 1), 0);
    }

    #[test]
    fn skip_search_keeps_character_positions_and_fallback() {
        assert_eq!(skip_text_position("aç!", 1, None), 3);
        assert_eq!(skip_text_position("  a", 1, Some(" ")), 3);
        assert_eq!(skip_text_position("é🙂!", 1, Some("é🙂")), 3);
        assert_eq!(skip_text_position("aç!", 5, None), 4);
    }

    #[test]
    fn numeric_conversion_scans_ascii_digits_after_unicode_prefixes() {
        assert_eq!(parse_numeric_prefix("a1.25z", 2).unwrap(), (1.25, 6));
        assert_eq!(parse_numeric_prefix("é-12x", 2).unwrap(), (-12.0, 5));
        assert!(parse_numeric_prefix("abc", 5).is_err());
    }

    #[test]
    fn substring_bounds_preserve_unicode_ranges_and_limits() {
        let text = "aç🙂z";
        let numeric = substring_bounds(text, 2, Value::Real(2.0)).unwrap();
        assert_eq!(numeric.end, 3);
        assert_eq!(&text[numeric.byte_begin..numeric.byte_end], "ç🙂");

        let delimiter = substring_bounds(text, 2, Value::Text("🙂".to_owned())).unwrap();
        assert_eq!(delimiter.end, 2);
        assert_eq!(&text[delimiter.byte_begin..delimiter.byte_end], "ç");

        let empty = substring_bounds(text, 9, Value::Real(2.0)).unwrap();
        assert_eq!(empty.end, 4);
        assert_eq!(&text[empty.byte_begin..empty.byte_end], "");
        assert!(substring_bounds(text, 1, Value::Real(-1.0)).is_err());
    }

    #[test]
    fn letter_sequence_bounds_keep_unicode_positions_and_fallback() {
        let text = "  été!";
        let letters = letter_sequence_bounds(text, 1);
        assert_eq!(letters.end + 1, 6);
        assert_eq!(&text[letters.byte_begin..letters.byte_end], "été");

        let none = letter_sequence_bounds(text, 6);
        assert_eq!(none.end + 1, 7);
        assert_eq!(&text[none.byte_begin..none.byte_end], "");
    }
}
