use potoo_lse_interpreter::{EditorConstruct as C, editor_analysis};

#[test]
fn projects_native_modes_bounds_and_calls() {
    let source =
        "10 TABLEAU CHAINE T[2], U[3]\n20 PROCEDURE &DBL(A, B, &F) LOCAL B\n30 &FOO(1, BAR(2, 3))";
    let declaration = editor_analysis(source, 1, &|| false).unwrap();
    assert_eq!(declaration.construct, C::VariableDeclaration);
    assert_eq!(declaration.variables[0].dimensions[0].lower_bound, Some(1));
    assert_eq!(declaration.variables[0].dimensions[0].upper_bound, Some(2));
    let procedure = editor_analysis(source, 2, &|| false).unwrap();
    assert_eq!(procedure.construct, C::Procedure);
    assert!(procedure.parameters[0].by_reference);
    let call = editor_analysis(source, 3, &|| false).unwrap().call.unwrap();
    assert_eq!(call.member, "FOO");
    assert_eq!(call.arguments, ["1", "BAR(2, 3)"]);
    assert!(editor_analysis(source, 1, &|| true).is_none());
}

#[test]
fn analysis_of_each_line_matches_full_inspection_with_incomplete_edits() {
    use potoo_lse_interpreter::{SourceConstruct, call_at, inspect_source};
    let source = "10 TABLEAU CHAINE T[2], U[3]\n20 PROCEDURE &DBL(A, B, &F) LOCAL B\nmalformed\n30 &FOO('é', 2)\n40 SI .VRAI. ALORS X <- 1\n50 X <-\n60 AFFICHER '🙂'\n";
    let lines = inspect_source(source, &|| false).unwrap();
    for line in 1..=source.lines().count() {
        let expected = lines.iter().find(|info| info.line == line);
        let actual = editor_analysis(source, line, &|| false);
        match (expected, actual) {
            (Some(expected), Some(actual)) => {
                assert_eq!(actual.name, expected.name);
                assert_eq!(actual.variables.len(), expected.variables.len());
                assert_eq!(actual.parameters.len(), expected.parameters.len());
                if expected.construct == SourceConstruct::Call {
                    let call = call_at(source, line, actual.column).unwrap();
                    let actual = actual.call.unwrap();
                    assert_eq!((actual.member, actual.arguments), call);
                }
            }
            (None, None) => {}
            _ => panic!("line {line} differs from full inspection"),
        }
    }
    assert!(editor_analysis(source, 0, &|| false).is_none());
    assert!(editor_analysis(source, 99, &|| false).is_none());
    let calls = std::cell::Cell::new(0);
    assert!(
        editor_analysis(source, 1, &|| {
            calls.set(calls.get() + 1);
            calls.get() >= 2
        })
        .is_none()
    );
}
