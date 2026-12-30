//! The `tango` command-line tool.
//!
//! Commands:
//!   tango run <file.tc>    check and run a program
//!   tango check <file.tc>  check a program without running it
//!   tango help             show usage
//!   tango version          show version
//!
//! Exit codes: 0 success, 1 the program had a diagnostic,
//! 2 usage or file error. No external crates: argument handling
//! stays hand-rolled until the CLI outgrows it (clap is deferred
//! in the design guide for exactly this reason).

use std::env;
use std::fs;
use std::process::ExitCode;
use tango_runtime::{
    check_source_with_loader_packs, run_source, run_source_bootstrap, run_source_with_loader_packs,
    Host, StdoutHost,
};
use tango_syntax::{codes, Diagnostic};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "help" || flag == "--help" || flag == "-h" => {
            print_cli("usage", &[]);
            ExitCode::SUCCESS
        }
        [flag] if flag == "version" || flag == "--version" || flag == "-V" => {
            println!("tango {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [] => guided_menu(),
        [command] if command == "try" => try_scratchpad(),
        [command] if command == "benchmark" => benchmark(),
        [command, rest @ ..] if command == "format" || command == "test" => {
            let path = rest.first().map(|s| s.as_str()).unwrap_or("main.tc");
            if command == "format" {
                format_file(path)
            } else {
                test_file(path)
            }
        }
        [command, word, platform] if command == "build" && word == "for" => build_for(platform),
        [command, name] if command == "new" => new_program(name),
        [command, code] if command == "explain" => explain(code),
        [command, word] if command == "help" => help_word(word),
        [command, rest @ ..] if command == "watch" || command == "fix" => {
            let path = rest.first().map(|s| s.as_str()).unwrap_or("main.tc");
            if command == "watch" {
                watch(path)
            } else {
                fix(path)
            }
        }
        [command, rest @ ..] if command == "run" || command == "check" => {
            // Argument logic lives in tools/cli.tc (1.15.0
            // run-plan); the host carries out the plan or
            // shows usage. A malformed plan is usage.
            let count = rest.len().to_string();
            let mut values: Vec<&str> = vec![command.as_str(), count.as_str()];
            values.extend(rest.iter().map(|arg| arg.as_str()));
            let lines = cli_lines("run-plan", &values);
            match lines.first().and_then(|line| parse_run_plan(line)) {
                Some((plan_command, path, modules, text, async_pack))
                    if plan_command == *command =>
                {
                    run_command(command, &path, modules, text, async_pack)
                }
                _ => {
                    eprint_cli("usage", &[]);
                    ExitCode::from(2)
                }
            }
        }
        [command, ..] => {
            eprint_cli("unknown", &[command]);
            ExitCode::from(2)
        }
    }
}

/// Parse one tools/cli.tc run-plan line:
/// plan|command|path|modules|text|async (flags 0/1).
/// The path may itself contain |, so flags split from
/// the right and the command from the left. Anything
/// malformed is None, which the caller shows as usage.
type RunPlan = (String, String, bool, bool, bool);

fn parse_run_plan(line: &str) -> Option<RunPlan> {
    let rest = line.strip_prefix("plan|")?;
    let (rest, async_flag) = rest.rsplit_once('|')?;
    let (rest, text_flag) = rest.rsplit_once('|')?;
    let (rest, modules_flag) = rest.rsplit_once('|')?;
    let (command, path) = rest.split_once('|')?;
    if command != "run" && command != "check" {
        return None;
    }
    let flag = |value: &str| match value {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    };
    Some((
        command.to_string(),
        path.to_string(),
        flag(modules_flag)?,
        flag(text_flag)?,
        flag(async_flag)?,
    ))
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
    let loader_base = base.clone();
    let loader = move |module: &str| fs::read_to_string(loader_base.join(module)).ok();
    let result = if command == "run" {
        let mut host = StdoutHost {
            file_root: Some(if base.as_os_str().is_empty() {
                std::path::PathBuf::from(".")
            } else {
                base.clone()
            }),
            ..StdoutHost::default()
        };
        if source.lines().any(|line| line.trim() == "allow files") {
            print!("This program wants to read and write files. Allow? (y/n) ");
            use std::io::Write;
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            let _ = std::io::stdin().read_line(&mut answer);
            host.allow_files = matches!(answer.trim().to_lowercase().as_str(), "y" | "yes");
            if !host.allow_files {
                println!("Files not allowed — the program will be told no.");
            }
        }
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
    // Module errors carry their own file + source; spans are
    // per-file offsets and must not render against main. A
    // module error whose source is unknown renders against
    // an empty source under its own file name, never against
    // the main source at a meaningless offset.
    let (path, source) = match (&diagnostic.file, &diagnostic.file_source) {
        (Some(file), Some(file_source)) => (file.as_str(), file_source.as_str()),
        (Some(file), None) => (file.as_str(), ""),
        _ => (path, source),
    };
    // Bounds-safe span handling: a span may start past the
    // end of the source it is rendered against (module
    // semantic/runtime errors did exactly this and panicked
    // on slicing), end before it starts, or land inside a
    // multi-byte character. Clamp and snap to char
    // boundaries; the caret count is capped at the rest of
    // the line so a whole-file span cannot flood stderr.
    let mut start = diagnostic.span.start.min(source.len());
    while start > 0 && !source.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = diagnostic.span.end.clamp(start, source.len());
    while end < source.len() && !source.is_char_boundary(end) {
        end += 1;
    }
    let (line, col) = tango_syntax::Span::new(start, end).line_col(source);
    let line_text = source.lines().nth(line - 1).unwrap_or("");
    let line_remaining = line_text.chars().count().saturating_sub(col - 1);
    let caret_count = source[start..end]
        .chars()
        .count()
        .max(1)
        .min(line_remaining.max(1))
        .min(120);
    format!(
        "error[{}]: {}\n --> {path}:{line}:{col}\n  |\n{line} | {line_text}\n  | {}{}\nhint: run `tango explain {}` for what this means\n",
        diagnostic.code,
        diagnostic.message,
        " ".repeat(col - 1),
        "^".repeat(caret_count),
        diagnostic.code,
    )
}

fn guided_menu() -> ExitCode {
    print_cli("menu", &[]);
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() || line.trim().is_empty() {
        print_cli("usage", &[]);
        return ExitCode::SUCCESS;
    }
    match line.trim() {
        "1" => run_command("run", "main.tc", true, true, true),
        "2" => {
            println!("Name for your program:");
            let mut n = String::new();
            let _ = std::io::stdin().read_line(&mut n);
            new_program(n.trim())
        }
        "3" => try_scratchpad(),
        "4" => {
            println!("Error code (like TC202):");
            let mut c = String::new();
            let _ = std::io::stdin().read_line(&mut c);
            explain(c.trim())
        }
        other => {
            print_cli("menu-choice", &[other]);
            ExitCode::SUCCESS
        }
    }
}
fn new_program(name: &str) -> ExitCode {
    if name.is_empty() || name.contains(['/', '\\']) {
        eprintln!("Give a simple name, like `tango new myapp`.");
        return ExitCode::from(2);
    }
    let dir = std::path::Path::new(name);
    if dir.exists() {
        eprintln!("`{name}` already exists — pick another name.");
        return ExitCode::from(2);
    }
    let made = fs::create_dir_all(dir).and_then(|()| fs::write(dir.join("main.tc"), "define name = \"world\"\nshow(\"Hello, {name}!\")\n")).and_then(|()| fs::write(dir.join("README.md"), format!("# {name}\n\nRun it:  tango run\nChange main.tc, then run again. `tango watch` re-runs on every save.\n")));
    match made {
        Ok(()) => {
            println!("Created {name}/main.tc — it already runs:\n  cd {name} && tango run");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
struct CaptureHost(Vec<String>);
impl Host for CaptureHost {
    fn print_line(&mut self, text: &str) {
        self.0.push(text.to_string());
    }
}
fn try_scratchpad() -> ExitCode {
    println!(
        "TangoCode scratchpad — type a line, see what happens. Empty line or Ctrl-D to finish."
    );
    let mut source = String::new();
    let mut shown = 0usize;
    loop {
        print!("tango> ");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        let candidate = format!("{source}{line}");
        let mut host = CaptureHost(Vec::new());
        match run_source_with_loader_packs(&candidate, &mut host, true, true, true, &|_| None) {
            Ok(()) => {
                for out in &host.0[shown.min(host.0.len())..] {
                    println!("{out}");
                }
                shown = host.0.len();
                source = candidate;
            }
            Err(d) => eprint!("{}", render_diagnostic("<scratchpad>", &candidate, &d)),
        }
    }
    ExitCode::SUCCESS
}
fn watch(path: &str) -> ExitCode {
    println!("Watching {path} — save to re-run, Ctrl-C to stop.");
    let mut last = None;
    loop {
        let stamp = fs::metadata(path).and_then(|m| m.modified()).ok();
        if stamp != last {
            last = stamp;
            let _ = run_command("run", path, true, true, true);
            println!("--- waiting for changes ---");
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}
fn fix(path: &str) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    let base = std::path::Path::new(path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let loader = move |m: &str| fs::read_to_string(base.join(m)).ok();
    match check_source_with_loader_packs(&source, true, true, true, &loader) {
        Ok(()) => {
            println!("{path} already checks clean — nothing to fix.");
            ExitCode::SUCCESS
        }
        Err(d) if d.code == "TC202" => {
            // `define x` that later changes: the safe fix is `change x`.
            if let Some(name) = d.message.split('`').nth(1) {
                let fixed =
                    source.replacen(&format!("define {name}"), &format!("change {name}"), 1);
                if fixed != source && fs::write(path, &fixed).is_ok() {
                    println!("Fixed: `define {name}` became `change {name}` (it changes later).");
                    return fix(path);
                }
            }
            eprint!("{}", render_diagnostic(path, &source, &d));
            ExitCode::from(1)
        }
        Err(d) => {
            eprintln!("No safe automatic fix for {} yet:", d.code);
            eprint!("{}", render_diagnostic(path, &source, &d));
            ExitCode::from(1)
        }
    }
}
fn explain(code: &str) -> ExitCode {
    // The explanation text itself comes from the tango-syntax
    // catalogue (single source); tools/cli.tc owns the wording
    // around it, including the unknown-code line.
    let explanation = codes::explain_code(code).unwrap_or("");
    print_cli("explain", &[code, explanation]);
    ExitCode::SUCCESS
}
fn help_word(word: &str) -> ExitCode {
    print_cli("help", &[word]);
    ExitCode::SUCCESS
}

fn benchmark() -> ExitCode {
    let programs: [(&str, &str); 5] = [
        ("startup (hello)", "show(\"hello\")"),
        ("function calls fib(25)", "function fib(n: Int) -> Int {\n  if n < 2 { return n }\n  fib(n - 1) + fib(n - 2)\n}\nshow(fib(25))"),
        ("loop 1,000,000", "change total = 0\nchange i = 0\nwhile i < 1000000 { total = total + i; i = i + 1 }\nshow(total)"),
        ("text building 20,000", "change out = \"\"\nchange i = 0\nwhile i < 20000 { out = out + \"x\"; i = i + 1 }\nshow(length(out))"),
        ("append 10,000", "change items: List<Int> = []\nchange i = 0\nwhile i < 10000 { items = append(items, i); i = i + 1 }\nshow(length(items))"),
    ];
    // Honest timing: benchmark programs are user programs,
    // so they run through the switched driver — TangoCode
    // front end, checker and runtime interpreting them.
    // There is no Rust-execution benchmark any more, and a
    // failed program reports its diagnostic instead of a
    // meaningless fast time.
    println!("TangoCode benchmark — lower is faster:");
    let mut any_failed = false;
    for (name, source) in programs {
        let mut times = Vec::new();
        let mut failure = None;
        for _ in 0..3 {
            let mut host = CaptureHost(Vec::new());
            let start = std::time::Instant::now();
            match run_source_with_loader_packs(source, &mut host, true, true, true, &|_| None) {
                Ok(()) => times.push(start.elapsed()),
                Err(diagnostic) => {
                    failure = Some(diagnostic);
                    break;
                }
            }
        }
        match failure {
            Some(diagnostic) => {
                any_failed = true;
                eprint!("{}", render_diagnostic("<benchmark>", source, &diagnostic));
                println!("  {name}: failed ({})", diagnostic.code);
            }
            None => {
                times.sort();
                println!("  {name}: {:.3}s", times[1].as_secs_f64());
            }
        }
    }
    if any_failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn build_for(platform: &str) -> ExitCode {
    let (target, label) = match platform {
        "linux" => ("x86_64-unknown-linux-gnu", "Linux"),
        "windows" => ("x86_64-pc-windows-gnu", "Windows"),
        "android" => ("aarch64-linux-android", "Android"),
        other => {
            eprintln!("I can build for linux, windows or android — not `{other}`.");
            return ExitCode::from(2);
        }
    };
    println!("Building TangoCode for {label} ({target})...");
    let status = std::process::Command::new("cargo")
        .args(["build", "--release", "--target", target])
        .status();
    match status {
        Ok(status) if status.success() => {
            println!("Built for {label}. The tango program is in target/{target}/release/");
            ExitCode::SUCCESS
        }
        Ok(_) => {
            eprintln!("That build did not finish. The {label} tools may not be installed yet — CI builds all three on every push.");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("could not start cargo: {error}");
            ExitCode::from(2)
        }
    }
}

/// Tools written in TangoCode, embedded so `tango format`,
/// the `tango test` report and the CLI wording (usage, menu,
/// help, explain, did-you-mean) run the exact tools/*.tc
/// sources (0.111.0 format/test, Phase 2 cli.tc, ADR 0013) —
/// no Rust copy to drift. The host only answers ask() and
/// grants the one file the user named.
const FORMAT_TOOL: &str = include_str!("../../../tools/format.tc");
const TEST_TOOL: &str = include_str!("../../../tools/test.tc");
const CLI_TOOL: &str = include_str!("../../../tools/cli.tc");

/// One run of tools/cli.tc: mode first, then that mode's
/// values, answered through ask() exactly like format/test.
fn cli_lines(mode: &str, values: &[&str]) -> Vec<String> {
    let mut answers = vec![mode.to_string()];
    answers.extend(values.iter().map(|value| value.to_string()));
    run_tool(CLI_TOOL, answers, std::path::PathBuf::from("."))
}

fn print_cli(mode: &str, values: &[&str]) {
    for line in cli_lines(mode, values) {
        println!("{line}");
    }
}

fn eprint_cli(mode: &str, values: &[&str]) {
    for line in cli_lines(mode, values) {
        eprintln!("{line}");
    }
}

struct ToolHost {
    answers: std::collections::VecDeque<String>,
    lines: Vec<String>,
    root: std::path::PathBuf,
}
impl Host for ToolHost {
    fn print_line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }
    fn ask(&mut self, _prompt: &str) -> Option<String> {
        self.answers.pop_front()
    }
    fn allow_files(&self) -> bool {
        true
    }
    fn file_root(&self) -> std::path::PathBuf {
        self.root.clone()
    }
}

fn run_tool(source: &str, answers: Vec<String>, root: std::path::PathBuf) -> Vec<String> {
    let mut host = ToolHost {
        answers: answers.into(),
        lines: Vec::new(),
        root,
    };
    // Embedded tools run on the Rust bootstrap interpreter;
    // user programs (run/check/try/watch/fix/test/benchmark/
    // menu) all go through the switched driver APIs above.
    match run_source_bootstrap(source, &mut host) {
        Ok(()) => host.lines,
        Err(d) => vec![format!("tool failed: {d:?}")],
    }
}

fn format_file(path: &str) -> ExitCode {
    // The tool is sandboxed to the file's folder and given only
    // its plain name, exactly like a user program (ADR 0026).
    let target = std::path::Path::new(path);
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let root = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    // Absolute roots: the sandbox canonicalises, relative is fine,
    // but a bare name in cwd must resolve the same either way.
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    if !target.exists() {
        eprintln!("could not read {path}: no such file");
        return ExitCode::FAILURE;
    }
    let lines = run_tool(FORMAT_TOOL, vec![name], root);
    match lines.first() {
        Some(line) if line.starts_with("formatted ") => {
            println!("formatted {path}");
            ExitCode::SUCCESS
        }
        Some(line) => {
            eprintln!("could not format {path}: {line}");
            ExitCode::FAILURE
        }
        None => {
            eprintln!("could not format {path}");
            ExitCode::FAILURE
        }
    }
}

fn test_report(passed: bool, path: &str) -> String {
    let result = if passed { "passed" } else { "failed" };
    run_tool(
        TEST_TOOL,
        vec![result.to_string(), path.to_string()],
        std::path::PathBuf::from("."),
    )
    .into_iter()
    .next()
    .unwrap_or_else(|| format!("{result}: {path}"))
}

fn test_file(path: &str) -> ExitCode {
    // Plain-words test runner: the host runs the file (no eval
    // in the language, on purpose); report wording is tools/test.tc.
    match fs::read_to_string(path) {
        Ok(source) => {
            let mut host = StdoutHost::default();
            match run_source(&source, &mut host) {
                Ok(()) => {
                    println!("{}", test_report(true, path));
                    ExitCode::SUCCESS
                }
                Err(d) => {
                    eprintln!("{}", test_report(false, path));
                    eprint!("{}", render_diagnostic(path, &source, &d));
                    ExitCode::FAILURE
                }
            }
        }
        Err(e) => {
            eprintln!("could not read {path}: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tango_syntax::Span;

    #[test]
    fn run_plan_lines_parse_or_usage() {
        // Table: valid plans (incl. | in path) and every
        // malformed shape the host must treat as usage.
        type PlanCase<'a> = (&'a str, Option<(&'a str, &'a str, bool, bool, bool)>);
        let cases: &[PlanCase] = &[
            (
                "plan|run|main.tc|0|0|0",
                Some(("run", "main.tc", false, false, false)),
            ),
            (
                "plan|check|a.tc|1|1|1",
                Some(("check", "a.tc", true, true, true)),
            ),
            (
                "plan|run|odd|name.tc|0|1|0",
                Some(("run", "odd|name.tc", false, true, false)),
            ),
            ("usage", None),
            ("", None),
            ("plan|run|main.tc|0|0", None),
            ("plan|run|main.tc|0|0|2", None),
            ("plan|dance|main.tc|0|0|0", None),
            ("plan|runmain.tc|0|0|0", None),
        ];
        for (line, wanted) in cases {
            let got = parse_run_plan(line);
            let wanted = wanted.map(|(c, p, m, t, a)| (c.to_string(), p.to_string(), m, t, a));
            assert_eq!(got, wanted, "{line}");
        }
    }

    #[test]
    fn render_diagnostic_never_panics_on_out_of_range_spans() {
        // Module semantic/runtime error: span is an offset in
        // the module, far past the end of the main source.
        // Rendering this used to panic on slicing.
        let module_source = "public define x = 1\nshow(nope)\n";
        let diagnostic = Diagnostic::new("TC201", "unknown", Span::new(25, 29))
            .in_file("helpers.tc", module_source);
        let rendered = render_diagnostic("main.tc", "show(1)\n", &diagnostic);
        assert!(rendered.contains("helpers.tc:2:6"), "{rendered}");
        assert!(rendered.contains("show(nope)"), "{rendered}");
        // Span past the end of its own source, end before
        // start, and inside a multi-byte character: clamped
        // and snapped, never a panic.
        for span in [Span::new(999, 1000), Span::new(5, 2), Span::new(6, 7)] {
            let diagnostic = Diagnostic::new("TC101", "boom", span);
            let rendered = render_diagnostic("main.tc", "show(é)\n", &diagnostic);
            assert!(rendered.contains("error[TC101]: boom"), "{rendered}");
            assert!(rendered.contains('^'), "{rendered}");
        }
        // File named but source unknown: renders under that
        // file, not against main at a meaningless offset.
        let mut diagnostic = Diagnostic::new("TC101", "boom", Span::new(50, 51));
        diagnostic.file = Some("ghost.tc".to_string());
        let rendered = render_diagnostic("main.tc", "show(1)\n", &diagnostic);
        assert!(rendered.contains("ghost.tc:1:1"), "{rendered}");
        assert!(!rendered.contains("show(1)"), "{rendered}");
    }
}
