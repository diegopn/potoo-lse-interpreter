use potoo_lse_interpreter::{EditorTokenKind as K, editor_tokens};

#[test]
fn tokens_use_native_spans_and_ignore_literals_and_comments() {
    let source = " 10 * commentaire 123\n20 aFfIcHeR 'é; SI', 12.5; SI .vrai. ALORS ALLER EN 30\n40 FAIRE X TANT QUE .FAUX.\n50 X <- aFfIcHeRxyz";
    let tokens = editor_tokens(source, &|| false).unwrap();
    let words: Vec<_> = tokens
        .iter()
        .map(|token| {
            source
                .chars()
                .skip(token.range.start)
                .take(token.range.len())
                .collect::<String>()
        })
        .collect();
    for expected in [
        "aFfIcHeR",
        "12.5",
        "SI",
        ".vrai.",
        "ALORS",
        "ALLER EN",
        "30",
        "FAIRE",
        "TANT QUE",
        ".FAUX.",
        "aFfIcHeRxyz",
    ] {
        assert!(
            words.iter().any(|word| word == expected),
            "{expected}: {words:?}"
        );
    }
    assert!(!words.iter().any(|word| word == "123" || word == "é"));
    assert!(
        tokens
            .iter()
            .zip(&words)
            .any(|(t, w)| t.kind == K::Number && w == "12.5")
    );
    assert!(tokens.iter().zip(&words).any(|(t, _)| t.kind == K::Keyword));

    assert!(
        tokens
            .iter()
            .zip(&words)
            .any(|(t, w)| t.kind == K::Identifier && w.ends_with("xyz"))
            || !source.contains("xyz")
    );
}

#[test]
fn cancellation_discards_partial_tokens_and_open_literals_are_not_code() {
    let checks = std::cell::Cell::new(0);
    let cancelled = || {
        checks.set(checks.get() + 1);
        checks.get() > 3
    };
    assert!(editor_tokens("first\nsecond\nthird", &cancelled).is_none());
    let tokens = editor_tokens("x = 'unclosed IF 123", &|| false).unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].kind, K::Identifier);
}

#[test]
fn lines_follow_numbered_comment_rules() {
    let source = "  ? 10 * comentário\n20 X <- 2 * 3\n* comment\n  \n30 AFFICHER '* text'";
    assert_eq!(potoo_lse_interpreter::editor_line(source, 1), None);
    assert_eq!(
        potoo_lse_interpreter::editor_line(source, 2),
        Some("20 X <- 2 * 3")
    );
    assert_eq!(potoo_lse_interpreter::editor_line(source, 3), None);
    assert_eq!(potoo_lse_interpreter::editor_line(source, 4), None);
    assert_eq!(
        potoo_lse_interpreter::editor_line(source, 5),
        Some("30 AFFICHER '* text'")
    );
}

#[test]
fn token_offsets_after_multibyte_literals_are_character_offsets() {
    let source = "10 AFFICHER 'été🙂', aLlEr EN 20";
    let chars: Vec<_> = source.chars().collect();
    let tokens = editor_tokens(source, &|| false).unwrap();
    let words: Vec<String> = tokens
        .iter()
        .map(|token| chars[token.range.clone()].iter().collect())
        .collect();
    assert!(words.iter().any(|word| word == "aLlEr EN"));
    assert!(words.iter().any(|word| word == "20"));
}

#[test]
fn catalog_keeps_longest_matches_and_identifier_boundaries() {
    let source = "10 aFfIcHeR X; SI X ALORS ALLER EN 20; aFfIcHeRx";
    let tokens = editor_tokens(source, &|| false).unwrap();
    let words: Vec<_> = tokens
        .iter()
        .map(|token| {
            let text: String = source
                .chars()
                .skip(token.range.start)
                .take(token.range.len())
                .collect();
            (text, token.kind)
        })
        .collect();
    assert!(words.contains(&("aFfIcHeR".into(), K::Keyword)));
    assert!(words.contains(&("ALLER EN".into(), K::Keyword)));
    assert!(words.contains(&("aFfIcHeRx".into(), K::Identifier)));
}

#[test]
fn streamed_tokens_keep_unicode_offsets_and_compound_keywords() {
    let source = "10 AFFICHER '🙂'; ALLER EN 20\n20 X <- .vrai.";
    let tokens = editor_tokens(source, &|| false).unwrap();
    let words: Vec<_> = tokens
        .iter()
        .map(|token| {
            let word: String = source
                .chars()
                .skip(token.range.start)
                .take(token.range.len())
                .collect();
            (word, token.kind)
        })
        .collect();
    assert!(words.contains(&("ALLER EN".into(), K::Keyword)));
    assert!(words.contains(&(".vrai.".into(), K::Keyword)));
    assert!(!words.iter().any(|(word, _)| word.contains('🙂')));
}
