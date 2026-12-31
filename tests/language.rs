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
fn mixed_case_variables_and_reference_parameters_share_storage() {
    let program = parse(
        "10 x <- 1\n20 &Incr(x)\n30 y <- X\n100 PROCEDURE &INCR(A)\n110 a <- A + 1\n120 RETOUR",
    )
    .unwrap();
    let execution = Interpreter::new(TestHost).run(&program).unwrap();
    assert_eq!(execution.variables.get("x"), Some(&Value::Real(2.0)));
    assert_eq!(execution.variables.get("y"), Some(&Value::Real(2.0)));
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

#[test]
fn counted_loop_skips_the_terminal_line_after_exhaustion() {
    let source =
        "10 S <- 0\n20 FAIRE 40 POUR I <- 1 JUSQUA 3\n30 S <- S+1\n40 S <- S+10\n50 T <- S";
    let mut interpreter = Interpreter::new(TestHost);
    let execution = interpreter.run(&parse(source).unwrap()).unwrap();
    assert_eq!(execution.variables.get("s"), Some(&Value::Real(33.0)));
    assert_eq!(execution.variables.get("t"), Some(&Value::Real(33.0)));
    let empty = source.replace("I <- 1 JUSQUA 3", "I <- 4 JUSQUA 3");
    let execution = interpreter.run(&parse(&empty).unwrap()).unwrap();
    assert_eq!(execution.variables.get("s"), Some(&Value::Real(0.0)));
}

#[test]
fn procedure_does_not_see_caller_locals() {
    let source = "10 X <- 1\n20 &AAA(5)\n30 TERMINER\n100 PROCEDURE &AAA(X) LOCAL X\n110 &BBB()\n120 RETOUR\n200 PROCEDURE &BBB()\n210 X <- X+1\n220 RETOUR";
    let mut interpreter = Interpreter::new(TestHost);
    let execution = interpreter.run(&parse(source).unwrap()).unwrap();
    assert_eq!(execution.variables.get("x"), Some(&Value::Real(2.0)));
}

#[test]
fn skp_preserves_local_default_and_explicit_character_set() {
    let source = "10 X1 <- SKP('abc!', 1)\n20 X2 <- SKP('  abc', 1)\n30 X3 <- SKP('abc', 1)\n40 X4 <- SKP('', 1)\n50 X5 <- SKP('abc!', 2)\n60 X6 <- SKP('  abc', 1, ' ')\n70 X7 <- SKP('é🙂!', 1, 'é🙂')\n80 X8 <- SKP('abc', 1, '')";
    let execution = Interpreter::new(TestHost)
        .run(&parse(source).unwrap())
        .unwrap();

    for (name, position) in [
        ("x1", 4.0),
        ("x2", 1.0),
        ("x3", 4.0),
        ("x4", 1.0),
        ("x5", 4.0),
        ("x6", 3.0),
        ("x7", 3.0),
        ("x8", 1.0),
    ] {
        assert_eq!(execution.variables.get(name), Some(&Value::Real(position)));
    }
}
