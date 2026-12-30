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
