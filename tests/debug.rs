use potoo_lse_interpreter::{
    DebugAction, DebugLocation, DebugSnapshot, DebugSource, DebugValue, Host, Interpreter,
    StoredValue, parse,
};

#[derive(Default)]
struct TestHost {
    debug: bool,
    stop_after: Option<usize>,
    stop_at_label: Option<i64>,
    polls: usize,
    output: String,
    events: Vec<(DebugLocation, Vec<(String, DebugValue)>)>,
    table_checks: Vec<(String, Vec<DebugValue>)>,
    records: std::collections::HashMap<(String, i64), StoredValue>,
    statement_events: Option<Vec<(DebugLocation, Vec<usize>)>>,
}

impl Host for TestHost {
    fn input(&mut self) -> Result<String, String> {
        Ok(String::new())
    }
    fn output(&mut self, text: &str) -> Result<(), String> {
        self.output.push_str(text);
        Ok(())
    }
    fn newline(&mut self, count: usize) -> Result<(), String> {
        self.output.push_str(&"\n".repeat(count));
        Ok(())
    }
    fn pause(&mut self, _: i64) -> Result<(), String> {
        Ok(())
    }
    fn date_time(&mut self) -> Result<String, String> {
        Ok(String::new())
    }
    fn random_unit(&mut self) -> Result<f64, String> {
        Ok(0.5)
    }
    fn should_stop(&mut self) -> bool {
        self.polls += 1;
        self.stop_after.is_some_and(|limit| self.polls > limit)
    }
    fn debug_enabled(&self) -> bool {
        self.debug
    }
    fn debug_each_statement(&self) -> bool {
        self.statement_events.is_some()
    }
    fn debug_statement(
        &mut self,
        location: &DebugLocation,
        path: &[usize],
        _: &DebugSnapshot,
    ) -> DebugAction {
        self.statement_events
            .as_mut()
            .unwrap()
            .push((location.clone(), path.to_vec()));
        DebugAction::Continue
    }
    fn debug_event(&mut self, location: &DebugLocation, snapshot: &DebugSnapshot) -> DebugAction {
        for (name, value) in snapshot.values() {
            if let DebugValue::Array { dimensions, .. } = value {
                let first = vec![1; dimensions.len()];
                let mut second = first.clone();
                second[0] = 2;
                assert!(
                    snapshot
                        .array_elements(name, &[vec![0; dimensions.len()]])
                        .is_err()
                );
                assert!(
                    snapshot
                        .array_elements(name, &vec![first.clone(); 65])
                        .is_err()
                );
                let values = snapshot.array_elements(name, &[first, second]).unwrap();
                self.table_checks.push((name.clone(), values));
            }
        }
        self.events
            .push((location.clone(), snapshot.values().to_vec()));
        if self.stop_at_label == Some(location.label) {
            DebugAction::Stop
        } else {
            DebugAction::Continue
        }
    }
    fn store_record(&mut self, file: &str, key: f64, value: StoredValue) -> Result<i64, String> {
        self.records.insert((file.to_owned(), key as i64), value);
        Ok(0)
    }
    fn load_record(&mut self, file: &str, key: f64) -> Result<(i64, Option<StoredValue>), String> {
        Ok((0, self.records.get(&(file.to_owned(), key as i64)).cloned()))
    }
    fn load_procedure_source(&mut self, name: &str) -> Result<Option<String>, String> {
        if name == "bad" {
            return Ok(Some(
                "100 PROCEDURE &BAD(N) LOCAL N\n110 RESULTAT N / 0\n120 RETOUR".into(),
            ));
        }
        Ok((name == "ext")
            .then(|| "100 PROCEDURE &EXT(N) LOCAL N\n110 RESULTAT N + 2\n120 RETOUR".into()))
    }
}

#[test]
fn debug_preserves_output_branches_recursion_and_external_locations() {
    let source = "\n10 X <- &FACT(5)\n20 Y <- &EXT(X)\n30 SI Y > 100 ALORS ALLER EN 50\n40 AFFICHER 0\n50 AFFICHER Y\n100 PROCEDURE &FACT(N) LOCAL N\n110 SI N = 0 ALORS RESULTAT 1 SINON RESULTAT N * &FACT(N - 1)\n120 RETOUR";
    let program = parse(source).unwrap();
    let mut plain = Interpreter::new(TestHost::default());
    plain.run(&program).unwrap();
    let mut debug = Interpreter::new(TestHost {
        debug: true,
        ..Default::default()
    });
    debug.run(&program).unwrap();
    assert_eq!(plain.host().output, debug.host().output);
    assert_eq!(debug.host().output, "122 \n");
    let events = &debug.host().events;
    assert_eq!(events[0].0.source_line, 2);
    assert_eq!(events[0].0.label, 10);
    assert_eq!(
        events
            .iter()
            .filter(|(l, _)| l.label == 110 && l.source == DebugSource::Main)
            .count(),
        6
    );
    assert!(
        events
            .iter()
            .any(|(l, _)| l.source == DebugSource::External("ext".into())
                && l.source_line == 2
                && l.label == 110)
    );
    assert!(!events.iter().any(|(l, _)| l.label == 40));
}

#[test]
fn live_tables_references_and_release_are_visible() {
    let program = parse("10 D <- 2\n20 TABLEAU T[D]\n30 T[2] <- 7\n40 &INC(T[2])\n50 LIBERER T\n60 AFFICHER D\n100 PROCEDURE &INC(A)\n110 A <- A + 1\n120 RETOUR").unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        ..Default::default()
    });
    interpreter.run(&program).unwrap();
    let host = interpreter.host();
    let (_, values) = host.events.iter().find(|(l, _)| l.label == 110).unwrap();
    assert!(values.contains(&("a".into(), DebugValue::Real(7.0))));
    assert!(
        host.table_checks
            .iter()
            .any(|(name, values)| name == "t" && values[1] == DebugValue::Real(8.0))
    );
    let (_, values) = host.events.iter().find(|(l, _)| l.label == 60).unwrap();
    assert!(!values.iter().any(|(name, _)| name == "t"));
}

#[test]
fn cancellation_polls_without_io_and_debug_can_stop_before_instruction() {
    let program = parse("10 X <- 0\n20 X <- X + 1\n30 ALLER EN 20").unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        stop_after: Some(10),
        ..Default::default()
    });
    assert!(interpreter.run(&program).is_err());
    assert!(interpreter.was_stopped());
    assert_eq!(interpreter.last_error_location().unwrap().label, 30);
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        stop_at_label: Some(20),
        ..Default::default()
    });
    assert!(interpreter.run(&program).is_err());
    assert!(interpreter.was_stopped());
    assert_eq!(interpreter.host().events.len(), 2);
    assert_eq!(interpreter.last_error_location().unwrap().label, 20);
}

#[test]
fn runtime_errors_report_innermost_original_location() {
    let program =
        parse("10 X <- &BAD(1)\n100 PROCEDURE &BAD(N) LOCAL N\n\n110 RESULTAT N / 0\n120 RETOUR")
            .unwrap();
    let mut interpreter = Interpreter::new(TestHost::default());
    assert!(interpreter.run(&program).is_err());
    let location = interpreter.last_error_location().unwrap();
    assert_eq!(location.source, DebugSource::Main);
    assert_eq!(location.procedure.as_deref(), Some("bad"));
    assert_eq!(location.source_line, 4);
    assert_eq!(location.label, 110);
    interpreter.run(&parse("10 X <- 1").unwrap()).unwrap();
    assert!(interpreter.last_error_location().is_none());
    assert!(!interpreter.was_stopped());
}

#[test]
fn captures_are_bounded() {
    let mut source = format!("10 CHAINE T\n20 T <- '{}'\n", "a".repeat(5000));
    for i in 0..140 {
        source.push_str(&format!("{} X{:04} <- 1\n", 30 + i * 10, i));
    }
    source.push_str("1500 AFFICHER 1");
    struct BoundsHost {
        text: bool,
        omitted: bool,
    }
    impl Host for BoundsHost {
        fn input(&mut self) -> Result<String, String> {
            Ok(String::new())
        }
        fn output(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn newline(&mut self, _: usize) -> Result<(), String> {
            Ok(())
        }
        fn pause(&mut self, _: i64) -> Result<(), String> {
            Ok(())
        }
        fn date_time(&mut self) -> Result<String, String> {
            Ok(String::new())
        }
        fn random_unit(&mut self) -> Result<f64, String> {
            Ok(0.5)
        }
        fn debug_enabled(&self) -> bool {
            true
        }
        fn debug_event(&mut self, _: &DebugLocation, snapshot: &DebugSnapshot) -> DebugAction {
            self.omitted |= snapshot.omitted_variables;
            assert!(snapshot.values().len() <= 128);
            for (_, value) in snapshot.values() {
                if let DebugValue::Text { value, truncated } = value {
                    if *truncated {
                        assert_eq!(value.chars().count(), 4096);
                        self.text = true;
                    }
                }
            }
            DebugAction::Continue
        }
    }
    let mut interpreter = Interpreter::new(BoundsHost {
        text: false,
        omitted: false,
    });
    interpreter.run(&parse(&source).unwrap()).unwrap();
    assert!(interpreter.host().text);
    assert!(interpreter.host().omitted);
}

#[test]
fn table_reference_and_record_storage_survive_debugging() {
    let program = parse("10 D <- 2\n20 TABLEAU T[D]\n30 T[2] <- 7\n40 &INC(T)\n50 GARER T, 1, 'db', S\n60 LIBERER T\n80 CHARGER T, 1, 'db', S\n90 AFFICHER T[2]\n100 PROCEDURE &INC(A)\n110 A[2] <- A[2] + 1\n120 RETOUR").unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        ..Default::default()
    });
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, "8 \n");
    assert!(
        interpreter
            .host()
            .table_checks
            .iter()
            .any(|(name, values)| { name == "a" && values[1] == DebugValue::Real(7.0) })
    );
    assert!(matches!(
        interpreter.host().records.get(&("db".into(), 1)),
        Some(StoredValue::Array { .. })
    ));
}

#[test]
fn external_errors_identify_the_loaded_source() {
    let program = parse("10 X <- &BAD(1)").unwrap();
    let mut interpreter = Interpreter::new(TestHost::default());
    assert!(interpreter.run(&program).is_err());
    let location = interpreter.last_error_location().unwrap();
    assert_eq!(location.source, DebugSource::External("bad".into()));
    assert_eq!(location.source_line, 2);
    assert_eq!(location.label, 110);
}

#[test]
fn multidimensional_reference_uses_one_based_indices() {
    let program = parse("10 D <- 2\n20 TABLEAU T[D,3]\n30 T[2,1] <- 7\n40 &INC(T[2,1])\n50 AFFICHER T[2,1]\n100 PROCEDURE &INC(A)\n110 A <- A + 1\n120 RETOUR").unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        ..Default::default()
    });
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, "8 \n");
    assert!(
        interpreter
            .host()
            .table_checks
            .iter()
            .any(|(name, values)| { name == "t" && values[1] == DebugValue::Real(8.0) })
    );
}

#[test]
fn uninitialized_reference_is_reported_without_creating_a_value() {
    let program =
        parse("10 &SET(X)\n20 AFFICHER X\n100 PROCEDURE &SET(A)\n110 A <- 4\n120 RETOUR").unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        ..Default::default()
    });
    interpreter.run(&program).unwrap();
    let (_, values) = interpreter
        .host()
        .events
        .iter()
        .find(|(l, _)| l.label == 110)
        .unwrap();
    assert!(values.contains(&("a".into(), DebugValue::Uninitialized)));
    assert_eq!(interpreter.host().output, "4 \n");
}

#[test]
fn statement_callbacks_are_opt_in_and_cancel_before_effects() {
    struct StatementHost {
        inner: TestHost,
        paths: Vec<Vec<usize>>,
        stop: bool,
    }
    impl Host for StatementHost {
        fn input(&mut self) -> Result<String, String> {
            unreachable!()
        }
        fn output(&mut self, text: &str) -> Result<(), String> {
            self.inner.output(text)
        }
        fn newline(&mut self, count: usize) -> Result<(), String> {
            self.inner.newline(count)
        }
        fn pause(&mut self, _: i64) -> Result<(), String> {
            unreachable!()
        }
        fn date_time(&mut self) -> Result<String, String> {
            unreachable!()
        }
        fn random_unit(&mut self) -> Result<f64, String> {
            unreachable!()
        }
        fn should_stop(&mut self) -> bool {
            self.stop
        }
        fn debug_enabled(&self) -> bool {
            true
        }
        fn debug_each_statement(&self) -> bool {
            true
        }
        fn debug_statement(
            &mut self,
            _: &DebugLocation,
            path: &[usize],
            _: &DebugSnapshot,
        ) -> DebugAction {
            self.paths.push(path.to_vec());
            if path == [1] {
                self.stop = true;
            }
            DebugAction::Continue
        }
    }
    let program = parse("10 X <- 1; AFFICHER X; X <- 2").unwrap();
    let mut interpreter = Interpreter::new(StatementHost {
        inner: TestHost::default(),
        paths: vec![],
        stop: false,
    });
    assert!(interpreter.run(&program).is_err());
    assert!(interpreter.was_stopped());
    assert_eq!(interpreter.host().paths, [vec![0], vec![1]]);
    assert!(interpreter.host().inner.output.is_empty());
    assert_eq!(interpreter.last_error_location().unwrap().label, 10);
}

#[test]
fn statement_locations_follow_unicode_and_selected_branches() {
    let source = "  10 X <- 1; AFFICHER 'é; ''x''', X\n20 SI .VRAI. ALORS DEBUT X <- 2; AFFICHER X; FIN\n30 SI .FAUX. ALORS X <- 3 SINON DEBUT X <- 4; AFFICHER X; FIN";
    let program = parse(source).unwrap();
    let mut interpreter = Interpreter::new(TestHost {
        debug: true,
        statement_events: Some(Vec::new()),
        ..Default::default()
    });
    interpreter.run(&program).unwrap();
    let events = interpreter.host().statement_events.as_ref().unwrap();
    let lines = source.lines().collect::<Vec<_>>();
    let column = |line: usize, text: &str| {
        let line = lines[line - 1];
        let byte = line.find(text).unwrap();
        line[..byte].chars().count() + 1
    };
    let expected = [
        (1, "X <- 1", vec![0]),
        (1, "AFFICHER", vec![1]),
        (2, "SI ", vec![0]),
        (2, "DEBUT", vec![0, 0]),
        (2, "X <- 2", vec![0, 0, 0]),
        (2, "AFFICHER", vec![0, 0, 1]),
        (3, "SI ", vec![0]),
        (3, "DEBUT", vec![0, 0]),
        (3, "X <- 4", vec![0, 0, 0]),
        (3, "AFFICHER", vec![0, 0, 1]),
    ];
    assert_eq!(events.len(), expected.len());
    for ((location, path), (line, text, expected_path)) in events.iter().zip(expected) {
        assert_eq!(location.source_line, line);
        assert_eq!(location.source_column, column(line, text), "{line}: {text}");
        assert_eq!(*path, expected_path);
    }
}

#[test]
fn nested_runtime_errors_keep_the_failing_statement_column() {
    let source = "10 X <- 1; SI .VRAI. ALORS X <- 1 / 0";
    let program = parse(source).unwrap();
    let mut interpreter = Interpreter::new(TestHost::default());
    assert!(interpreter.run(&program).is_err());
    let location = interpreter.last_error_location().unwrap();
    let byte = source.rfind("X <-").unwrap();
    assert_eq!(location.source_column, source[..byte].chars().count() + 1);
}
