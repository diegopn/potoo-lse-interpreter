use potoo_lse_interpreter::{SourceConstruct as C, inspect_source};

#[test]
fn inspects_native_statements_around_incomplete_lines() {
    let source = "* note\n10 CHAINE Nom, Ville\n20 X <-\n30 AFFICHER 'a; ''b'''; Y <- 2\n40 LIRE X, Y\n50 SI X = 1 ALORS AFFICHER X\n60 ALLER EN 10";
    let lines = inspect_source(source, &|| false).unwrap();
    assert_eq!(
        lines.iter().map(|line| line.line).collect::<Vec<_>>(),
        [2, 4, 5, 6, 7]
    );
    assert_eq!(lines[0].construct, C::VariableDeclaration);
    assert_eq!(lines[0].variables[0].name, "nom");
    assert_eq!(lines[0].variables[0].type_name, "CHAINE");
    assert_eq!(lines[1].construct, C::Output);
    assert_eq!(lines[1].identifiers, ["Y"]);
    assert_eq!(lines[2].construct, C::Input);
    assert_eq!(lines[3].construct, C::Decision);
    assert_eq!(lines[4].construct, C::Other);
}

#[test]
fn reports_procedure_modes_and_native_array_dimensions() {
    let source = "10 TABLEAU CHAINE T[2], U[3]\n20 PROCEDURE &DBL(A, B, &F) LOCAL B\n30 RESULTAT A * 2\n40 RETOUR";
    let lines = inspect_source(source, &|| false).unwrap();
    assert_eq!(lines[0].variables[0].dimensions, [Some(2)]);
    assert_eq!(lines[0].variables[1].dimensions, [Some(3)]);
    assert_eq!(lines[1].construct, C::Procedure);
    assert_eq!(lines[1].name.as_deref(), Some("dbl"));
    assert!(lines[1].parameters[0].by_reference);
    assert!(!lines[1].parameters[1].by_reference);
    assert_eq!(lines[1].parameters[2].type_name, "PROCEDURE");
    assert!(!lines[1].parameters[2].by_reference);
    assert_eq!(lines[2].construct, C::Return);
}

#[test]
fn cancellation_returns_no_partial_results() {
    let checks = std::cell::Cell::new(0);
    let result = inspect_source("10 X <- 1\n20 Y <- 2", &|| {
        checks.set(checks.get() + 1);
        checks.get() >= 2
    });
    assert!(result.is_none());
}
