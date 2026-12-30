use potoo_lse_interpreter::{editor_expression, editor_output_line_break};

#[test]
fn reports_implicit_newlines_from_the_native_display_statement() {
    let source = "10 AFFICHER 1; AFFICHER [F8.2] 2; AFFICHER [/] 3; X <- 4\n20 afficher 5";
    assert_eq!(editor_output_line_break(source, 1, 4), Some(true));
    let formatted = source.find("AFFICHER [F8.2]").unwrap() + 1;
    let explicit = source.find("AFFICHER [/]").unwrap() + 1;
    let assignment = source.find("X <-").unwrap() + 1;
    assert_eq!(editor_output_line_break(source, 1, formatted), Some(false));
    assert_eq!(editor_output_line_break(source, 1, explicit), None);
    assert_eq!(editor_output_line_break(source, 1, assignment), None);
    assert_eq!(editor_output_line_break(source, 2, 4), Some(true));
    assert_eq!(editor_output_line_break(source, 0, 1), None);
    assert_eq!(editor_output_line_break(source, 1, 0), None);
    assert_eq!(
        editor_expression(source, 1, formatted)
            .unwrap()
            .text
            .as_deref(),
        Some("2")
    );
}

#[test]
fn rejects_malformed_formats_and_non_output_statements() {
    assert_eq!(
        editor_output_line_break("10 AFFICHER [broken] 1", 1, 4),
        None
    );
    assert_eq!(editor_output_line_break("10 LIRE X", 1, 4), None);
}
