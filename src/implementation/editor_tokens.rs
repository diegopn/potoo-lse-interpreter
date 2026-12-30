/// A token for source presentation. Ranges count Unicode characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorToken {
    pub range: std::ops::Range<usize>,
    pub kind: EditorTokenKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorTokenKind {
    Keyword,
    Number,
    Identifier,
}

/// Returns lexer tokens, including identifiers not in the language catalog.
/// Open strings and comments are excluded. Cancellation discards partial results.
pub fn editor_tokens(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<EditorToken>> {
    let mut catalog: Vec<_> = crate::LANGUAGE_KEYWORDS
        .iter()
        .chain(crate::BUILTIN_FUNCTIONS)
        .copied()
        .collect();
    catalog.sort_unstable_by_key(|word| std::cmp::Reverse(word.len()));
    let mut result = Vec::new();
    let mut base = 0;
    for line in source.split('\n') {
        if cancelled() {
            return None;
        }
        if super::syntax::comment_start(line).is_some() {
            base += line.chars().count() + 1;
            continue;
        }

        let mut lexemes = Vec::new();
        let collect = |range, word| lexemes.push((range, word));
        super::syntax::lex_for_editor(line, collect, cancelled)?;
        let bytes: Vec<_> = line
            .char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(line.len()))
            .collect();
        let mut consumed = 0;
        for (range, word) in lexemes {
            if range.start < consumed {
                continue;
            }
            if cancelled() {
                return None;
            }
            let start = range.start;
            let mut end = range.end;
            let kind = if !word {
                EditorTokenKind::Number
            } else {
                let start_byte = bytes[start];
                let end_byte = bytes[end];
                let matched = catalog.iter().find_map(|keyword| {
                    let candidate_end = start_byte.checked_add(keyword.len())?;
                    let candidate = line.get(start_byte..candidate_end)?;
                    if candidate_end < end_byte || !candidate.eq_ignore_ascii_case(keyword) {
                        return None;
                    }
                    if keyword
                        .as_bytes()
                        .last()
                        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                        && line
                            .as_bytes()
                            .get(candidate_end)
                            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    {
                        return None;
                    }
                    Some(start + keyword.chars().count())
                });
                if let Some(keyword_end) = matched {
                    end = keyword_end;
                    EditorTokenKind::Keyword
                } else {
                    EditorTokenKind::Identifier
                }
            };
            consumed = end;
            result.push(EditorToken {
                range: base + start..base + end,
                kind,
            });
        }
        base += line.chars().count() + 1;
    }
    (!cancelled()).then_some(result)
}
