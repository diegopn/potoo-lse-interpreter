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

fn keyword_catalog() -> &'static [Vec<(&'static str, usize)>; 256] {
    static CATALOG: std::sync::OnceLock<[Vec<(&str, usize)>; 256]> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut buckets: [Vec<(&str, usize)>; 256] = std::array::from_fn(|_| Vec::new());
        for &word in crate::LANGUAGE_KEYWORDS
            .iter()
            .chain(crate::BUILTIN_FUNCTIONS)
        {
            let first = word.as_bytes()[0].to_ascii_uppercase();
            buckets[usize::from(first)].push((word, word.chars().count()));
        }
        for bucket in &mut buckets {
            bucket.sort_unstable_by_key(|(word, _)| std::cmp::Reverse(word.len()));
        }
        buckets
    })
}

/// Returns lexer tokens, including identifiers not in the language catalog.
/// Open strings and comments are excluded. Cancellation discards partial results.
pub fn editor_tokens(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<EditorToken>> {
    let catalog = keyword_catalog();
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

        let mut consumed = 0;
        let mut token_cancelled = false;
        let mut collect = |range: std::ops::Range<usize>,
                           bytes: std::ops::Range<usize>,
                           word: bool| {
            if range.start < consumed {
                return;
            }
            if cancelled() {
                token_cancelled = true;
                return;
            }
            let start = range.start;
            let mut end = range.end;
            let kind = if !word {
                EditorTokenKind::Number
            } else {
                let start_byte = bytes.start;
                let end_byte = bytes.end;
                let first = line.as_bytes()[start_byte].to_ascii_uppercase();
                let matched =
                    catalog[usize::from(first)]
                        .iter()
                        .find_map(|&(keyword, characters)| {
                            let candidate_end = start_byte.checked_add(keyword.len())?;
                            let candidate = line.get(start_byte..candidate_end)?;
                            if candidate_end < end_byte || !candidate.eq_ignore_ascii_case(keyword)
                            {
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
                            Some(start + characters)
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
        };
        super::syntax::lex_for_editor(line, &mut collect, cancelled)?;
        if token_cancelled {
            return None;
        }
        base += line.chars().count() + 1;
    }
    (!cancelled()).then_some(result)
}
