use potoo_lse_interpreter::{Host, Interpreter, Value, parse};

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
