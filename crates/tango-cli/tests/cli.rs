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
fn run_prints_the_value_and_exits_zero() {
    let path = temp_program("add", "2 + 3 + 4\n");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "9\n");
}

#[test]
fn check_accepts_a_valid_program_quietly() {
    let path = temp_program("check-ok", "(2 + 3);");
    let output = tango(&["check", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

#[test]
fn malformed_program_reports_location_and_exits_one() {
    let path = temp_program("bad", "2 & 3\n");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("error[TC001]"), "stderr was: {err}");
    assert!(err.contains(":1:3"), "stderr was: {err}");
    assert!(err.contains("2 & 3"), "stderr was: {err}");
    assert!(err.contains('^'), "stderr was: {err}");
    assert_eq!(stdout(&output), "");
}

#[test]
fn overflow_exits_one_without_printing() {
    let path = temp_program("overflow", "9223372036854775807 + 1");
    let output = tango(&["run", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("error[TC101]"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn missing_file_exits_two() {
    let output = tango(&["run", "no-such-file-12345.tc"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("cannot read"));
}

#[test]
fn help_and_version_work() {
    let help = tango(&["--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("tango run <file.tc>"));

    let version = tango(&["--version"]);
    assert!(version.status.success());
    assert!(stdout(&version).starts_with("tango "));
}

#[test]
fn no_arguments_is_a_usage_error() {
    let output = tango(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("Usage:"));
}
