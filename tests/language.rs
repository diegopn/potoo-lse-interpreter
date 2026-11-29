use potoo_lse_interpreter::parse;

#[test]
fn public_api_parses_numbered_faire_loop() {
    parse("10 S <- 0\n20 FAIRE 40 POUR I <- 1 JUSQUA 3\n30 S <- S + I\n40 I <- I\n50 AFFICHER S")
        .expect("numbered FAIRE loop should parse");
}
