use potoo_lse_interpreter::{DebugAction, DebugLocation, DebugSnapshot, Host, Interpreter, parse};

#[test]
fn deeply_nested_expressions_report_syntax_errors() {
    for expr in [
        format!("{}1{}", "(".repeat(100), ")".repeat(100)),
        format!("{}1", "- ".repeat(100)),
        format!("{}1{}", "ABS(".repeat(100), ")".repeat(100)),
        format!("1{}", " + 1".repeat(100)),
    ] {
        assert!(parse(&format!("10 X <- {expr}")).is_err());
    }
    assert!(parse("10 X <- ABS((1 + 2) * (-3))").is_ok());
}

struct ScopeHost;
impl Host for ScopeHost {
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
    fn debug_event(&mut self, location: &DebugLocation, snapshot: &DebugSnapshot) -> DebugAction {
        if location.label == 210 {
            assert!(snapshot.values().iter().any(|(name, _)| name == "x"));
            assert!(!snapshot.values().iter().any(|(name, _)| name == "y"));
        }
        DebugAction::Continue
    }
}
#[test]
fn debugger_excludes_caller_only_names() {
    let source = "10 X <- 7\n20 &AAA(42)\n30 TERMINER\n100 PROCEDURE &AAA(Y) LOCAL Y\n110 &BBB()\n120 RETOUR\n200 PROCEDURE &BBB()\n210 AFFICHER X\n220 RETOUR";
    Interpreter::new(ScopeHost)
        .run(&parse(source).unwrap())
        .unwrap();
}
