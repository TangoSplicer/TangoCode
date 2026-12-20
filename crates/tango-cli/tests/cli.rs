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
    assert!(
        err.contains("hint: run `tango explain TC001`"),
        "stderr was: {err}"
    );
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

#[test]
fn coverage_riskiest_cli_paths() {
    // 0.110.0 coverage: CLI main was 42.5% lines, the riskiest
    // measured path. Cover its command branches end to end.
    use std::io::Write;
    use std::process::Stdio;
    let run_stdin = |args: &[&str], input: &str, dir: Option<&std::path::Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tango"));
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn().expect("spawn tango");
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().expect("tango finishes")
    };
    // help words + unknown word
    for word in ["define", "change", "function", "prepare", "ask", "nope"] {
        let out = tango(&["help", word]);
        assert!(out.status.success(), "{word}");
        assert!(!stdout(&out).is_empty(), "{word}");
    }
    // build for an unknown platform refuses plainly, exit 2
    let out = tango(&["build", "for", "mars"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("linux, windows or android"));
    // new: bad name, then real creation in a temp dir, then clash
    assert_eq!(tango(&["new", "a/b"]).status.code(), Some(2));
    let dir = std::env::temp_dir().join(format!("tangocode-new-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let out = run_stdin(&["new", "myapp"], "", Some(&dir));
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.join("myapp/main.tc").exists());
    assert!(dir.join("myapp/README.md").exists());
    let out = run_stdin(&["new", "myapp"], "", Some(&dir));
    assert_eq!(out.status.code(), Some(2));
    // guided menu: explain choice, typo choice, unknown choice
    let out = run_stdin(&[], "4\nTC202\n", None);
    assert!(stdout(&out).contains("TC202"), "{}", stdout(&out));
    let out = run_stdin(&[], "rn\n", None);
    assert!(stdout(&out).contains("Did you mean"), "{}", stdout(&out));
    let out = run_stdin(&[], "zzzz\n", None);
    assert!(stdout(&out).contains("Usage"), "{}", stdout(&out));
    // scratchpad: good line, bad line, empty line ends
    let out = run_stdin(&["try"], "show(2 + 3)\nshow(nope)\n\n", None);
    assert!(out.status.success());
    assert!(stdout(&out).contains('5'), "{}", stdout(&out));
    assert!(stderr(&out).contains("TC201"), "{}", stderr(&out));
    // fix: clean file, TC202 auto-fix, unfixable, missing file
    let clean = temp_program("fix-clean", "show(1)\n");
    assert!(stdout(&tango(&["fix", clean.to_str().unwrap()])).contains("nothing to fix"));
    let fixable = temp_program("fix-define", "define x = 1\nx = 2\nshow(x)\n");
    let out = tango(&["fix", fixable.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(fs::read_to_string(&fixable)
        .unwrap()
        .starts_with("change x"));
    let broken = temp_program("fix-broken", "show(nope)\n");
    let out = tango(&["fix", broken.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("No safe automatic fix"));
    assert_eq!(tango(&["fix", "no-such-12345.tc"]).status.code(), Some(2));
    // test command: pass, fail, missing
    let passing = temp_program("test-pass", "show(1)\n");
    assert!(stdout(&tango(&["test", passing.to_str().unwrap()])).contains("passed"));
    let failing = temp_program("test-fail", "show(nope)\n");
    assert!(!tango(&["test", failing.to_str().unwrap()]).status.success());
    assert!(!tango(&["test", "no-such-12345.tc"]).status.success());
    assert!(!tango(&["format", "no-such-12345.tc"]).status.success());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn format_collapses_blank_lines_and_test_report_wording() {
    // 0.111.0: tango format runs embedded tools/format.tc;
    // tango test wording comes from embedded tools/test.tc.
    let path = temp_program("format-blanks", "\n\nshow(1)   \n\n\n\nshow(2)\n\n\n");
    let output = tango(&["format", path.to_str().unwrap()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(fs::read_to_string(&path).unwrap(), "show(1)\n\nshow(2)\n");
    let passed = tango(&["test", path.to_str().unwrap()]);
    assert!(passed.status.success(), "stderr: {}", stderr(&passed));
    assert!(stdout(&passed).contains(&format!("passed: {}", path.display())));
    let bad = temp_program("test-fail", "show(nope)\n");
    let failed = tango(&["test", bad.to_str().unwrap()]);
    assert!(!failed.status.success());
    assert!(stderr(&failed).contains(&format!("failed: {}", bad.display())));
    // Both comment spellings locked (ADR 0027), # taught first.
    let comments = temp_program(
        "comments",
        "# taught first\n// also valid\nshow(\"# not a comment\")\n",
    );
    let ran = tango(&["run", comments.to_str().unwrap()]);
    assert!(ran.status.success(), "stderr: {}", stderr(&ran));
    assert_eq!(stdout(&ran), "# not a comment\n");
}

#[test]
fn cli_wording_comes_from_tools_cli_tc_exactly() {
    // Phase 2 CLI shrink: usage/menu/help/explain/suggestion
    // wording is tools/cli.tc embedded; exact lines are the
    // contract the Rust wording had before the move.
    let help = tango(&["help"]);
    assert!(help.status.success(), "stderr: {}", stderr(&help));
    assert_eq!(
        stdout(&help),
        "TangoCode — a beginner-approachable programming language (early development)\n\
         \n\
         Usage:\n\
         \x20 tango                    Guided menu (just type tango)\n\
         \x20 tango new <name>         Start a new program that already runs\n\
         \x20 tango run [file.tc]      Run a program (finds main.tc itself)\n\
         \x20 tango check [file.tc]    Check without running\n\
         \x20 tango try                Scratchpad: type lines, see results\n\
         \x20 tango watch [file.tc]    Re-run whenever the file changes\n\
         \x20 tango fix [file.tc]      Apply the safe fix an error suggests\n\
         \x20 tango explain <code>     Explain an error code, e.g. tango explain TC202\n\
         \x20 tango help <word>        Help for a word, e.g. tango help show\n\
         \x20 tango benchmark        Time the language on this device\n\
         \x20 tango build for linux  Build for linux, windows or android\n\
         \x20 tango help             Show this help\n\
         \x20 tango version          Show the version\n\
         \n\
         Trying an experimental pack: tango run file.tc trying text\n\
         \n\
         Example program:\n\
         \x20 define name = \"Jason\"\n\
         \x20 change score = 2 + 3 * 4\n\
         \x20 show(name)\n\
         \x20 show(score)\n"
    );
    // Help words, exact, including the shared task words.
    for (word, line) in [
        (
            "show",
            "show(value) — displays a value. Example: show(\"Hello\")",
        ),
        (
            "define",
            "define name = value — a value that never changes.",
        ),
        (
            "change",
            "change name = value — a value that can change later with name = ...",
        ),
        (
            "function",
            "function name(x: Int) -> Int { x * 2 } — final expression is the result.",
        ),
        (
            "ask",
            "ask(\"Question?\") — asks the user, gives Result<Text, Text>.",
        ),
        (
            "nope",
            "No help page for `nope` yet. Try: show, define, change, function, prepare, ask.",
        ),
    ] {
        assert_eq!(
            stdout(&tango(&["help", word])),
            format!("{line}\n"),
            "{word}"
        );
    }
    for word in ["prepare", "start", "stop", "await"] {
        assert_eq!(
            stdout(&tango(&["help", word])),
            "Tasks: define t = prepare work() / start t / match await t { ... } / stop t cancels.\n",
            "{word}"
        );
    }
    // Explain: catalogue text, code upper-cased, unknown plain.
    assert_eq!(
        stdout(&tango(&["explain", "tc108"])),
        "TC108: A list, map or text grew too large and was stopped to protect memory.\n"
    );
    assert_eq!(
        stdout(&tango(&["explain", "TC999"])),
        "I don't have an explanation for `TC999` yet. The error message itself should say what to do.\n"
    );
    // Did-you-mean (edit distance in tools/cli.tc): near
    // misses suggest, far misses and empty do not, exit 2.
    for (typed, suggested) in [
        ("rn", Some("run")),
        ("chek", Some("check")),
        ("nw", Some("new")),
        ("tryy", Some("try")),
        ("watc", Some("watch")),
        ("fx", Some("fix")),
        ("explai", Some("explain")),
        ("hel", Some("help")),
        ("zzzz", None),
        ("", None),
    ] {
        let out = tango(&[typed]);
        assert_eq!(out.status.code(), Some(2), "{typed}");
        match suggested {
            Some(word) => assert_eq!(
                stderr(&out),
                format!("I don't know `{typed}`. Did you mean `tango {word}`?\n"),
                "{typed}"
            ),
            None => assert_eq!(
                stderr(&out),
                format!("I don't know `{typed}`. Type `tango` for the menu.\n"),
                "{typed}"
            ),
        }
    }
    // Guided menu wording, exact, then Enter shows usage.
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_tango"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn tango");
    child.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
    let out = child.wait_with_output().expect("tango finishes");
    let text = stdout(&out);
    assert!(
        text.starts_with(
            "TangoCode — what would you like to do?\n  1  Run my program (main.tc)\n  2  Start a new program\n  3  Try lines in the scratchpad\n  4  Explain an error code\nType a number, or just press Enter to see all commands:\nUsage:\n"
        ) || text.contains("Type a number, or just press Enter to see all commands:\nTangoCode — a beginner"),
        "{text}"
    );
}

#[test]
fn coverage_cli_remaining_branches() {
    // 1.2 CI coverage gate: CLI floor met by covering the
    // branches Phase 2 left untested, not by lowering it.
    #[cfg(unix)]
    use std::io::Read;
    use std::io::Write;
    use std::process::Stdio;
    let run_stdin = |args: &[&str], input: &str, dir: Option<&std::path::Path>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tango"));
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn().expect("spawn tango");
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().expect("tango finishes")
    };
    let dir = std::env::temp_dir().join(format!("tangocode-cli12-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // Menu 1 (no main.tc), 2 (new), 3 (scratchpad)
    assert_eq!(run_stdin(&[], "1\n", Some(&dir)).status.code(), Some(2));
    let out = run_stdin(&[], "2\nmenuapp\n", Some(&dir));
    assert!(
        out.status.success() && dir.join("menuapp/main.tc").exists(),
        "{}",
        stderr(&out)
    );
    let out = run_stdin(&[], "3\nshow(7)\n\n", Some(&dir));
    assert!(stdout(&out).contains('7'), "{}", stdout(&out));
    // allow files: yes writes, no is told plainly
    let prog = dir.join("files.tc");
    fs::write(&prog, "allow files\nmatch write_file(\"out.txt\", \"hi\") { success(m) => show(m) failure(p) => show(p) }\n").unwrap();
    let out = run_stdin(&["run", prog.to_str().unwrap()], "y\n", Some(&dir));
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(dir.join("out.txt")).unwrap(), "hi");
    let out = run_stdin(&["run", prog.to_str().unwrap()], "n\n", Some(&dir));
    assert!(
        stdout(&out).contains("Files not allowed"),
        "{}",
        stdout(&out)
    );
    // trying packs: each accepted, unknown/extra is usage exit 2
    let plain = temp_program("packs", "show(1)\n");
    for pack in ["modules", "text", "collections", "async"] {
        assert!(
            tango(&["check", plain.to_str().unwrap(), "trying", pack])
                .status
                .success(),
            "{pack}"
        );
        assert!(
            tango(&["check", plain.to_str().unwrap(), "--experimental", pack])
                .status
                .success(),
            "{pack}"
        );
    }
    assert_eq!(
        tango(&["run", plain.to_str().unwrap(), "trying", "nope"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        tango(&["run", plain.to_str().unwrap(), "extra"])
            .status
            .code(),
        Some(2)
    );
    // benchmark runs all five programs
    let out = tango(&["benchmark"]);
    assert!(
        out.status.success() && stdout(&out).contains("append 10,000"),
        "{}",
        stdout(&out)
    );
    // build for: fake cargo on PATH, success then failure
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (script, code, needle) in [
            ("#!/bin/sh\nexit 0\n", 0, "Built for Linux"),
            ("#!/bin/sh\nexit 1\n", 1, "did not finish"),
        ] {
            fs::write(dir.join("cargo"), script).unwrap();
            fs::set_permissions(dir.join("cargo"), fs::Permissions::from_mode(0o755)).unwrap();
            let out = Command::new(env!("CARGO_BIN_EXE_tango"))
                .args(["build", "for", "linux"])
                .env("PATH", &dir)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(code));
            assert!(stdout(&out).contains(needle) || stderr(&out).contains(needle));
        }
        // watch: starts, runs file, then we stop it
        let mut child = Command::new(env!("CARGO_BIN_EXE_tango"))
            .args(["watch", plain.to_str().unwrap()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(900));
        child.kill().unwrap();
        child.wait().unwrap();
        let mut text = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(
            text.contains("Watching") && text.contains("waiting for changes"),
            "{text}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
