use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct SourceFile(PathBuf);

impl SourceFile {
    fn new(extension: &str, source: &str) -> Self {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "potoo-potoo-lse-{}-{id}.{extension}",
            std::process::id()
        ));
        fs::write(&path, source).expect("temporary source should be writable");
        Self(path)
    }
}

impl Drop for SourceFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_source(source: &str, prefix_args: &[&str], input: Option<&[u8]>) -> Output {
    let source = SourceFile::new("lse", source);
    let mut child = Command::new(env!("CARGO_BIN_EXE_potoo-lse"))
        .args(prefix_args)
        .arg(&source.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI should start");
    if let Some(input) = input {
        child
            .stdin
            .as_mut()
            .expect("stdin should be piped")
            .write_all(input)
            .expect("test input should be writable");
    }
    drop(child.stdin.take());
    child.wait_with_output().expect("CLI should finish")
}

fn assert_output(output: &Output, expected: &[u8]) {
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected);
}

#[test]
fn cli_runs_documented_example_and_matches_exact_stdout() {
    let output = run_source("10 AFFICHER 42\n", &[], None);
    assert_output(&output, b"42 \n");
}

#[test]
fn cli_reads_standard_input_and_matches_exact_stdout() {
    let output = run_source("10 LIRE X\n20 AFFICHER X\n", &[], Some(b"42\n"));
    assert_output(&output, b"42 \n");
}

#[test]
fn cli_executes_reference_feature_and_matches_exact_stdout() {
    let output = run_source(
        "10 S <- 0\n20 FAIRE 40 POUR I <- 1 JUSQUA 3\n30 S <- S + I\n40 I <- I\n50 AFFICHER S\n",
        &[],
        None,
    );
    assert_output(&output, b"6 \n");
}

#[test]
fn cli_preserves_unicode_string_search_skip_and_numeric_conversion() {
    let output = run_source(
        "10 AFFICHER POS('café café', 1, 'é')\n20 AFFICHER SKP('  a', 1, ' ')\n30 AFFICHER CNB('a1.25z', 2)\n",
        &[],
        None,
    );
    assert_output(&output, b"4 \n3 \n1.25 \n");
}

#[test]
fn cli_preserves_unicode_substring_modify_pointer_and_letter_run() {
    let output = run_source(
        "10 AFFICHER SCH('aç🙂z', 2, 2)\n20 AFFICHER PTR('  été!', 3)\n30 AFFICHER MCH('aç🙂z', 2, 2, 'ж')\n40 AFFICHER GRL('  été!', 1)\n",
        &[],
        None,
    );
    assert_output(&output, "ç🙂\n6 \naжz\nété\n".as_bytes());
}

#[test]
fn cli_flushes_large_buffered_output_before_exit() {
    let output = run_source(
        "10 I <- 0\n20 FAIRE 30 POUR I <- 1 JUSQUA 10000\n30 AFFICHER 'x'\n",
        &[],
        None,
    );
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len(), 20_000);
    assert!(output.stdout.chunks_exact(2).all(|line| line == b"x\n"));
}

#[test]
fn cli_flushes_output_before_reporting_runtime_errors() {
    let output = run_source("10 AFFICHER 'avant'\n20 X <- 1 / 0\n", &[], None);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"avant\n");
}

#[test]
fn cli_rejects_malformed_source_with_useful_diagnostic() {
    let output = run_source("AFFICHER 1\n", &[], None);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("1:"),
        "missing source line and column: {stderr}"
    );
    assert!(
        stderr.to_lowercase().contains("numéro"),
        "missing useful diagnostic: {stderr}"
    );
}

#[test]
fn rejects_unclosed_escaped_text_and_retries_invalid_input() {
    assert!(
        !run_source("10 AFFICHER 'abc''\n", &[], None)
            .status
            .success()
    );
    assert_output(
        &run_source("10 LIRE X\n20 AFFICHER X\n", &[], Some(b"abc\n42\n")),
        b"42 \n",
    );
    assert!(
        !run_source("10 LIRE X\n", &[], Some(b"abc\n"))
            .status
            .success()
    );
    assert_output(
        &run_source("10 AFFICHER REP('',1000000000)\n", &[], None),
        b"\n",
    );
}

#[test]
fn storage_cannot_delete_an_unrelated_file() {
    let directory = env::temp_dir().join(format!("potoo-lse-storage-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("victim"), "ordinary data").unwrap();
    let source = SourceFile::new("lse", "10 SUPPRIMER 'victim'\n");
    let output = Command::new(env!("CARGO_BIN_EXE_potoo-lse"))
        .arg(&source.0)
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        fs::read_to_string(directory.join("victim")).unwrap(),
        "ordinary data"
    );
    let source = SourceFile::new(
        "lse",
        "10 X <- 42\n20 GARER X, 1, 'records', S\n30 SUPPRIMER 'records'\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_potoo-lse"))
        .arg(&source.0)
        .current_dir(&directory)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!directory.join("records").exists());
    fs::remove_dir_all(directory).unwrap();
}
