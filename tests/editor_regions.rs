use potoo_lse_interpreter::{SourceRegionKind, editor_regions};

#[test]
fn native_regions_handle_unicode_comments_and_open_literals() {
    let source = "10 ECRIRE 'β''γ'\n20 * note\n30 ECRIRE 'open";
    let chars = source.chars().collect::<Vec<_>>();
    let actual = editor_regions(source, &|| false)
        .unwrap()
        .into_iter()
        .map(|r| (chars[r.range].iter().collect::<String>(), r.kind, r.closed))
        .collect::<Vec<_>>();
    let expected = [
        ("'β''γ'", SourceRegionKind::Literal, true),
        ("* note", SourceRegionKind::Comment, false),
        ("'open", SourceRegionKind::Literal, false),
    ];
    assert_eq!(
        actual,
        expected
            .into_iter()
            .map(|(text, kind, closed)| (text.to_owned(), kind, closed))
            .collect::<Vec<_>>()
    );
    assert!(editor_regions(source, &|| true).is_none());
}

#[test]
fn long_lines_can_be_cancelled_during_region_scanning() {
    let source = format!("10 ECRIRE '{}", "é".repeat(20_000));
    let checks = std::cell::Cell::new(0);
    let cancelled = || {
        checks.set(checks.get() + 1);
        checks.get() > 3
    };
    assert!(editor_regions(&source, &cancelled).is_none());
}
