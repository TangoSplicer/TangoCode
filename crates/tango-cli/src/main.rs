//! The `tango` command-line tool.
//!
//! Commands:
//!   tango run <file.tc>    check and run a program
//!   tango check <file.tc>  check a program without running it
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
use tango_runtime::{check_source_with_loader_packs, run_source_with_loader_packs, StdoutHost};
use tango_syntax::Diagnostic;

const USAGE: &str = "\
TangoCode — a beginner-approachable programming language (early development)

Usage:
  tango run [--experimental async]... <file.tc>    Run a TangoCode program
  tango check [--experimental async]... <file.tc>  Check a program without running it
  tango --help           Show this help
  tango --version        Show the version

Example program:
  define name = \"Jason\"
  change score = 2 + 3 * 4
  show(name)
  show(score)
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
        [command, rest @ ..] if (command == "run" || command == "check") && !rest.is_empty() => {
            let (mut modules, mut text, mut async_pack) = (false, false, false);
            let mut path = None;
            let mut i = 0;
            let mut valid = true;
            while i < rest.len() {
                if rest[i] == "--experimental" && i + 1 < rest.len() {
                    match rest[i + 1].as_str() {
                        "modules" => modules = true,
                        "text" => text = true,
                        "collections" => {}
                        "async" => async_pack = true,
                        _ => valid = false,
                    }
                    i += 2;
                } else if path.is_none() {
                    path = Some(rest[i].as_str());
                    i += 1;
                } else {
                    valid = false;
                    i += 1;
                }
            }
            match (valid, path) {
                (true, Some(path)) => run_command(command, path, modules, text, async_pack),
                _ => {
                    eprint!("{USAGE}");
                    ExitCode::from(2)
                }
            }
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run_command(command: &str, path: &str, modules: bool, text: bool, async_pack: bool) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("error: cannot read `{path}`: {error}");
            return ExitCode::from(2);
        }
    };

    let base = std::path::Path::new(path)
        .parent()
        .map(|parent| parent.to_path_buf())
        .unwrap_or_default();
    let loader = move |module: &str| fs::read_to_string(base.join(module)).ok();
    let result = if command == "run" {
        let mut host = StdoutHost;
        run_source_with_loader_packs(&source, &mut host, modules, text, async_pack, &loader)
    } else {
        check_source_with_loader_packs(&source, modules, text, async_pack, &loader)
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
