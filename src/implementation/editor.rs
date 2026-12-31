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
            super::syntax::lex_regions_for_editor(
                line,
                line_index + 1,
                |range, closed| {
                    regions.push(SourceRegion {
                        range: base + range.start..base + range.end,
                        kind: SourceRegionKind::Literal,
                        closed,
                    });
                },
                cancelled,
            )?;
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
