//! The `tango` command-line tool.
//!
//! Work order 1 commands:
//!   tango run <file.tc>    parse, evaluate and print the value
//!   tango check <file.tc>  parse only; report diagnostics
//!   tango --help           show usage
//!   tango --version        show version
//!
//! Exit codes: 0 success, 1 the program had a diagnostic,
//! 2 usage or file error. No external crates: argument handling
//! stays hand-rolled until the CLI outgrows it (clap is deferred
//! in the design guide for exactly this reason).

use std::env;
use std::fs;
use std::process::ExitCode;
use tango_runtime::{check_source, run_source, StdoutHost};
use tango_syntax::Diagnostic;

const USAGE: &str = "\
TangoCode — a beginner-approachable programming language (early development)

Usage:
  tango run <file.tc>    Run a TangoCode program and print its value
  tango check <file.tc>  Check a program without running it
  tango --help           Show this help
  tango --version        Show the version

Work order 1 grammar (provisional): one integer expression using
integer literals, + and parentheses, e.g.  2 + 3 + 4
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--help" || flag == "-h" => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        [flag] if flag == "--version" || flag == "-V" => {
            println!("tango {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [command, path] if command == "run" || command == "check" => run_command(command, path),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_command(command: &str, path: &str) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("error: cannot read `{path}`: {error}");
            return ExitCode::from(2);
        }
    };

    let result = if command == "run" {
        let mut host = StdoutHost;
        run_source(&source, &mut host).map(|_| ())
    } else {
        check_source(&source)
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(diagnostic) => {
            eprint!("{}", render_diagnostic(path, &source, &diagnostic));
            ExitCode::from(1)
        }
    }
}

/// Render a diagnostic with file, line, column and a caret underline:
///
/// ```text
/// error[TC001]: unexpected character `&`
///  --> examples/bad.tc:1:3
///   |
/// 1 | 2 & 3
///   |   ^
/// ```
fn render_diagnostic(path: &str, source: &str, diagnostic: &Diagnostic) -> String {
    let (line, col) = diagnostic.span.line_col(source);
    let line_text = source.lines().nth(line - 1).unwrap_or("");
    let caret_count = source[diagnostic.span.start..diagnostic.span.end.min(source.len())]
        .chars()
        .count()
        .max(1);
    format!(
        "error[{}]: {}\n --> {path}:{line}:{col}\n  |\n{line} | {line_text}\n  | {}{}\n",
        diagnostic.code,
        diagnostic.message,
        " ".repeat(col - 1),
        "^".repeat(caret_count),
    )
}
