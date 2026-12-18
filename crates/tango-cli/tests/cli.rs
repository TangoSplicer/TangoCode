//! End-to-end tests for the `tango` binary: exact stdout, stderr
//! shape and exit codes are the contract a beginner sees first.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn tango(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tango"))
        .args(args)
        .output()
        .expect("tango binary runs")
}

fn temp_program(name: &str, source: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("tangocode-test-{}-{name}.tc", std::process::id()));
    fs::write(&path, source).expect("write temp program");
    path
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn run_shows_the_value_and_exits_zero() {
    let path = temp_program("add", "show(2 + 3 + 4)\n");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "9\n");
}

#[test]
fn first_real_program_runs_end_to_end() {
    let path = temp_program(
        "hello",
        "define name = \"Jason\"\nchange score = 2 + 3 * 4\nshow(name)\nshow(score)\nscore = score + 1\nshow(score)\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "Jason\n14\n15\n");
}

#[test]
fn decisions_example_runs_end_to_end() {
    let path = temp_program(
        "decisions",
        "change score = 14\nif score >= 10 {\n  show(\"You win\")\n} else {\n  show(\"Keep going\")\n}\nchange count = 3\nwhile count > 0 {\n  show(count)\n  count = count - 1\n}\nshow(\"Done\")\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "You win\n3\n2\n1\nDone\n");
}

#[test]
fn functions_example_runs_end_to_end() {
    let path = temp_program(
        "functions",
        "function double(score: Int) -> Int {\n  score * 2\n}\nfunction factorial(n: Int) -> Int {\n  if n <= 1 { return 1 }\n  n * factorial(n - 1)\n}\nshow(double(21))\nshow(factorial(5))\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "42\n120\n");
}

#[test]
fn numerics_example_runs_end_to_end() {
    let path = temp_program(
        "numerics",
        "show(0.1 + 0.2)\nshow(7 / 2)\nshow(7 % 2)\ndefine price: Decimal = 2\nshow(price + 0.5)\nshow(Float64(1) / Float64(4))\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "0.3\n3.5\n1\n2.5\n0.25\n");
}

#[test]
fn results_example_runs_end_to_end() {
    let path = temp_program(
        "results",
        "function divide(top: Decimal, bottom: Decimal) -> Result<Decimal, Text> {\n if bottom == 0 { return failure(\"Cannot divide by zero\") }\n success(top / bottom)\n}\nmatch divide(7, 2) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}\nmatch divide(1, 0) {\n success(answer) => show(answer)\n failure(problem) => show(problem)\n}\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "3.5\nCannot divide by zero\n");
}

#[test]
fn calculator_example_runs_end_to_end() {
    let path = temp_program(
        "calculator",
        "show(sin(degrees(90)))\nmatch power(2, 10) { success(r) => show(r) failure(p) => show(p) }\n",
    );
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1.0\n1024.0\n");
}

#[test]
fn collections_need_experimental_flag() {
    let path = temp_program(
        "collections",
        "define scores = [1, 2, 3]\nshow(scores[1])\n",
    );
    let denied = tango(&["run", path.to_str().unwrap()]);
    assert!(denied.status.success(), "graduated: {}", stderr(&denied));
    assert_eq!(
        stdout(&denied),
        "2
"
    );
    let allowed = tango(&[
        "run",
        "--experimental",
        "collections",
        path.to_str().unwrap(),
    ]);
    assert!(allowed.status.success(), "stderr: {}", stderr(&allowed));
    assert_eq!(stdout(&allowed), "2\n");
}

#[test]
fn check_accepts_a_valid_program_quietly() {
    let path = temp_program("check-ok", "define x = 2 + 3\nshow(x);");
    let output = tango(&["check", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

#[test]
fn check_catches_semantic_errors_without_running() {
    let path = temp_program("check-define", "show(\"hi\")\ndefine pi = 3\npi = 4\n");
    let output = tango(&["check", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("error[TC202]"));
    assert_eq!(stdout(&output), "", "check never runs the program");
}

#[test]
fn malformed_program_reports_location_and_exits_one() {
    let path = temp_program("bad", "show(2 & 3)\n");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("error[TC001]"), "stderr was: {err}");
    assert!(err.contains(":1:8"), "stderr was: {err}");
    assert!(err.contains("show(2 & 3)"), "stderr was: {err}");
    assert!(err.contains('^'), "stderr was: {err}");
    assert_eq!(stdout(&output), "");
}

#[test]
fn overflow_exits_one_without_printing() {
    let path = temp_program("overflow", "show(9223372036854775807 + 1)");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("error[TC101]"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn missing_file_exits_two() {
    let path = temp_program("unused", "");
    let _ = fs::remove_file(&path);
    let output = tango(&["run", "no-such-file-12345.tc"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("cannot read"));
}

#[test]
fn help_and_version_work() {
    let help = tango(&["--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("tango run [file.tc]"));
    assert!(stdout(&help).contains("show(score)"));

    let version = tango(&["--version"]);
    assert!(version.status.success());
    assert!(stdout(&version).starts_with("tango "));
}

#[test]
fn no_arguments_is_a_usage_error() {
    // No arguments now opens the guided menu; with no input it
    // prints help and succeeds (ADR 0014).
    let output = tango(&[]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("what would you like to do?"));
}

#[test]
fn cli_is_forgiving_and_teaches() {
    let typo = tango(&["rn"]);
    assert!(stderr(&typo).contains("Did you mean `tango run`?"));
    let explain = tango(&["explain", "TC202"]);
    assert!(stdout(&explain).contains("tango fix"));
    // Every catalogue code explains, incl. retired; unknown is plain.
    for code in ["TC001", "tc109", "TC217", "TC226", "TC229"] {
        let out = tango(&["explain", code]);
        assert!(out.status.success(), "{code}");
        assert!(!stdout(&out).contains("don't have"), "{code}");
    }
    assert!(stdout(&tango(&["explain", "TC217"])).contains("Retired"));
    assert!(stdout(&tango(&["explain", "TC999"])).contains("don't have"));
    let help = tango(&["help", "show"]);
    assert!(stdout(&help).contains("show(value)"));
}

#[test]
fn format_preserves_indentation_and_only_trims_trailing_space() {
    // Indented function, trailing spaces/tabs, a blank line with
    // spaces on it, and no final newline. Formatting may remove
    // the trailing space and add the newline — nothing else.
    let messy =
        "function double(score: Int) -> Int {   \n    score * 2\t\n}\n   \n\tshow(double(21))  ";
    let expected = "function double(score: Int) -> Int {\n    score * 2\n}\n\n\tshow(double(21))\n";
    let path = temp_program("format-indent", messy);
    let output = tango(&["format", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), format!("formatted {}\n", path.display()));
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    // Formatting again changes nothing (idempotent).
    let again = tango(&["format", path.to_str().unwrap()]);
    assert!(again.status.success(), "stderr: {}", stderr(&again));
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}
