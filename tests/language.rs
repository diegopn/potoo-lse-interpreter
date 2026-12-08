use potoo_lse_interpreter::{Diagnostic, Host, Interpreter, Span, Value, parse};

struct TestHost;

impl Host for TestHost {
    fn input(&mut self) -> Result<String, String> {
        Ok(String::new())
    }

    fn output(&mut self, _text: &str) -> Result<(), String> {
        Ok(())
    }

    fn newline(&mut self, _count: usize) -> Result<(), String> {
        Ok(())
    }

    fn pause(&mut self, _line: i64) -> Result<(), String> {
        Ok(())
    }

    fn date_time(&mut self) -> Result<String, String> {
        Ok(String::new())
    }

    fn random_unit(&mut self) -> Result<f64, String> {
        Ok(0.5)
    }

    fn load_procedure_source(&mut self, name: &str) -> Result<Option<String>, String> {
        Ok((name == "dubl")
            .then(|| "100 PROCEDURE &dubl(N) LOCAL N\n110 RESULTAT N * 2\n120 RETOUR".to_owned()))
    }
}

#[test]
fn public_api_parses_numbered_faire_loop() {
    parse("10 S <- 0\n20 FAIRE 40 POUR I <- 1 JUSQUA 3\n30 S <- S + I\n40 I <- I\n50 AFFICHER S")
        .expect("numbered FAIRE loop should parse");
}

#[test]
fn declarations_and_arrays_keep_symbol_updates_visible_to_later_statements() {
    let source =
        "10 CHAINE T\n20 BOOLEEN B\n30 TABLEAU N[2]\n40 T <- 'ok'\n50 B <- .VRAI.\n60 N[2] <- 7";
    let program = parse(source).expect("declarations and array should parse");
    let execution = Interpreter::new(TestHost)
        .run(&program)
        .expect("declared values should run");

    assert!(matches!(execution.variables.get("t"), Some(Value::Text(value)) if value == "ok"));
    assert_eq!(execution.variables.get("b"), Some(&Value::Boolean(true)));
    let Some(Value::Array(array)) = execution.variables.get("n") else {
        panic!("numeric table should be initialized");
    };
    assert_eq!(array.borrow().dimensions(), &[2]);
    assert_eq!(array.borrow().elements()[1], Value::Real(7.0));
}

#[test]
fn duplicate_declaration_keeps_its_message_and_source_span() {
    let diagnostics = parse("10 TABLEAU N[2]\n20 CHAINE N")
        .expect_err("a table name cannot be redeclared as a string");

    assert_eq!(
        diagnostics,
        vec![Diagnostic {
            span: Span { line: 2, column: 8 },
            message: "`N` est déjà déclaré".into(),
        }]
    );
}

#[test]
fn public_api_parses_graphics_and_storage_statement_families() {
    parse(
        "10 FORME F\n20 PAGE P\n30 MOTIF 1 = F\n40 TRACE 1\n50 CIBLE F, P\n60 GARER F, 1, 'db', S\n70 CHARGER F, 1, 'db', S\n80 SUPPRIMER 'db', 1\n90 EXECUTER 'prog', 1, S",
    )
    .expect("graphics and storage statements should parse");
}

#[test]
fn control_flow_diagnostic_keeps_its_message_and_source_span() {
    let diagnostics = parse("10 SI 1 AFFICHER 2").expect_err("SI requires ALORS");

    assert_eq!(
        diagnostics,
        vec![Diagnostic {
            span: Span { line: 1, column: 1 },
            message: "ALORS attendu dans SI".into(),
        }]
    );
}

#[test]
fn in_source_procedures_preserve_reference_and_value_parameters() {
    let source = "10 X <- 1\n20 Y <- &ADD(4)\n30 &INCR(X)\n100 PROCEDURE &INCR(A)\n110 A <- A + 1\n120 RETOUR\n200 PROCEDURE &ADD(N) LOCAL N\n210 RESULTAT N + 1\n220 RETOUR";
    let program = parse(source).expect("procedure sample should parse");
    let execution = Interpreter::new(TestHost)
        .run(&program)
        .expect("procedure sample should run");

    assert_eq!(execution.variables.get("x"), Some(&Value::Real(2.0)));
    assert_eq!(execution.variables.get("y"), Some(&Value::Real(5.0)));
}

#[test]
fn recursive_functions_keep_each_frames_local_value() {
    let source = "10 X <- &FACT(6)\n100 PROCEDURE &FACT(N) LOCAL N\n110 SI N = 0 ALORS RESULTAT 1 SINON RESULTAT N * &FACT(N - 1)\n120 RETOUR";
    let program = parse(source).expect("recursive procedure sample should parse");
    let execution = Interpreter::new(TestHost)
        .run(&program)
        .expect("recursive procedure sample should run");

    assert_eq!(execution.variables.get("x"), Some(&Value::Real(720.0)));
}

#[test]
fn host_loaded_procedures_are_available_for_calls() {
    let program = parse("10 X <- &DUBL(21)").expect("host procedure call should parse");
    let execution = Interpreter::new(TestHost)
        .run(&program)
        .expect("host procedure should load and run");

    assert_eq!(execution.variables.get("x"), Some(&Value::Real(42.0)));
}
