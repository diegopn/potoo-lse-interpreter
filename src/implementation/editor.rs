/// A lexical region for source presentation. Ranges count Unicode characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRegion {
    pub range: std::ops::Range<usize>,
    pub kind: SourceRegionKind,
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceRegionKind {
    Literal,
    Comment,
}

/// Returns the parser's comment and literal regions, including open literals.
pub fn editor_regions(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<SourceRegion>> {
    let mut regions = Vec::new();
    let mut base = 0;
    for (line_index, line) in source.split('\n').enumerate() {
        if cancelled() {
            return None;
        }
        if let Some(start) = super::syntax::comment_start(line) {
            regions.push(SourceRegion {
                range: base + line[..start].chars().count()..base + line.chars().count(),
                kind: SourceRegionKind::Comment,
                closed: false,
            });
        } else {
            let mut text = line;
            let mut offset = 0;
            loop {
                let status =
                    super::syntax::lex_with_regions(text, line_index + 1, |range, closed| {
                        regions.push(SourceRegion {
                            range: base + offset + range.start..base + offset + range.end,
                            kind: SourceRegionKind::Literal,
                            closed,
                        });
                    });
                let Err(error) = status else { break };
                if error.message == "chaîne non terminée" {
                    break;
                }
                let skip = error.span.column;
                let Some((byte, character)) = text.char_indices().nth(skip.saturating_sub(1))
                else {
                    break;
                };
                text = &text[byte + character.len_utf8()..];
                offset += skip;
                if text.is_empty() {
                    break;
                }
            }
        }
        base += line.chars().count() + 1;
    }
    (!cancelled()).then_some(regions)
}

/// Returns the original line when it contains code, excluding blank and
/// numbered or unnumbered comment lines.
pub fn editor_line(source: &str, line: usize) -> Option<&str> {
    let raw = source.lines().nth(line.checked_sub(1)?)?;
    (!raw.trim().is_empty() && super::syntax::comment_start(raw).is_none()).then_some(raw)
}
