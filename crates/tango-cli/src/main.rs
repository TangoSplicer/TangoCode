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
    check_source_with_loader_packs, run_source, run_source_with_loader_packs, Host, StdoutHost,
};
use tango_syntax::{codes, Diagnostic};

const USAGE: &str = "\
TangoCode — a beginner-approachable programming language (early development)

Usage:
  tango                    Guided menu (just type tango)
  tango new <name>         Start a new program that already runs
  tango run [file.tc]      Run a program (finds main.tc itself)
  tango check [file.tc]    Check without running
  tango try                Scratchpad: type lines, see results
  tango watch [file.tc]    Re-run whenever the file changes
  tango fix [file.tc]      Apply the safe fix an error suggests
  tango explain <code>     Explain an error code, e.g. tango explain TC202
  tango help <word>        Help for a word, e.g. tango help show
  tango benchmark        Time the language on this device
  tango build for linux  Build for linux, windows or android
  tango help             Show this help
  tango version          Show the version

Trying an experimental pack: tango run file.tc trying text

Example program:
  define name = \"Jason\"
  change score = 2 + 3 * 4
  show(name)
  show(score)
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "help" || flag == "--help" || flag == "-h" => {
            print!("{USAGE}");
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
            let rest: Vec<String> = if rest.is_empty() {
                vec!["main.tc".to_string()]
            } else {
                rest.to_vec()
            };
            let rest = &rest[..];
            let (mut modules, mut text, mut async_pack) = (false, false, false);
            let mut path = None;
            let mut i = 0;
            let mut valid = true;
            while i < rest.len() {
                if (rest[i] == "trying" || rest[i] == "--experimental") && i + 1 < rest.len() {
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
        [command, ..] => {
            if let Some(suggestion) = suggest(command) {
                eprintln!("I don't know `{command}`. Did you mean `tango {suggestion}`?");
            } else {
                eprintln!("I don't know `{command}`. Type `tango` for the menu.");
            }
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

fn suggest(command: &str) -> Option<&'static str> {
    let known = [
        "run", "check", "new", "try", "watch", "fix", "explain", "help",
    ];
    known
        .iter()
        .copied()
        .min_by_key(|k| distance(command, k))
        .filter(|k| distance(command, k) <= 2)
}
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            cur.push(
                (prev[j] + 1)
                    .min(cur[j - 1] + 1)
                    .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1])),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}
fn guided_menu() -> ExitCode {
    println!("TangoCode — what would you like to do?\n  1  Run my program (main.tc)\n  2  Start a new program\n  3  Try lines in the scratchpad\n  4  Explain an error code\nType a number, or just press Enter to see all commands:");
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() || line.trim().is_empty() {
        print!("{USAGE}");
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
        other => match suggest(other) {
            Some(s) => {
                println!("Did you mean `tango {s}`?");
                ExitCode::SUCCESS
            }
            None => {
                print!("{USAGE}");
                ExitCode::SUCCESS
            }
        },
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
    match codes::explain_code(code) {
        Some(text) => println!("{}: {text}", code.to_uppercase()),
        None => println!(
            "I don't have an explanation for `{code}` yet. The error message itself should say what to do."
        ),
    }
    ExitCode::SUCCESS
}
fn help_word(word: &str) -> ExitCode {
    let text = match word {
        "show" => "show(value) — displays a value. Example: show(\"Hello\")",
        "define" => "define name = value — a value that never changes.",
        "change" => "change name = value — a value that can change later with name = ...",
        "function" => "function name(x: Int) -> Int { x * 2 } — final expression is the result.",
        "prepare" | "start" | "stop" | "await" => {
            "Tasks: define t = prepare work() / start t / match await t { ... } / stop t cancels."
        }
        "ask" => "ask(\"Question?\") — asks the user, gives Result<Text, Text>.",
        _ => {
            println!(
                "No help page for `{word}` yet. Try: show, define, change, function, prepare, ask."
            );
            return ExitCode::SUCCESS;
        }
    };
    println!("{text}");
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
    println!("TangoCode benchmark — lower is faster:");
    for (name, source) in programs {
        let mut times = Vec::new();
        for _ in 0..3 {
            let mut host = CaptureHost(Vec::new());
            let start = std::time::Instant::now();
            let _ = run_source_with_loader_packs(source, &mut host, true, true, true, &|_| None);
            times.push(start.elapsed());
        }
        times.sort();
        println!("  {name}: {:.3}s", times[1].as_secs_f64());
    }
    ExitCode::SUCCESS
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

/// Tools written in TangoCode, embedded so `tango format` and
/// the `tango test` report run the exact tools/*.tc sources
/// (0.111.0, ADR 0013) — no Rust copy to drift. The host only
/// answers ask() and grants the one file the user named.
const FORMAT_TOOL: &str = include_str!("../../../tools/format.tc");
const TEST_TOOL: &str = include_str!("../../../tools/test.tc");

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
    match run_source(source, &mut host) {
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
            match tango_runtime::run_source(&source, &mut host) {
                Ok(()) => {
                    println!("{}", test_report(true, path));
                    ExitCode::SUCCESS
                }
                Err(d) => {
                    eprintln!("{}: {d:?}", test_report(false, path));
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
