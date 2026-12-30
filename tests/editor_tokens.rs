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
