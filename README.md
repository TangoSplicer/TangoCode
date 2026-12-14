# TangoCode

A general-purpose, beginner-approachable but advanced-capable programming
language for scripting, Linux and Windows desktop software and — later —
Android applications. Development is Termux-first; the compiler and runtime are
written in Rust; the interpreter comes first, a bytecode engine later,
native compilation only if measurements justify it.

> **Status: early development, Work order 2 slice 2e.** What exists
> today is a small executable slice, not the language described in the
> design guide: statements, `define`/`change` bindings, assignment,
> `show(...)` output, `Text`, checked integer arithmetic (`+ - *`),
> `Bool`, comparisons, word logic (`and`/`or`/`not`), `if`/`else`,
> blocks, `while` loops, and `function` definitions with typed
> parameters, final-expression results, `return`, recursion,
> numerics per ADR 0005 (`Decimal`, division, `Float64`), and
> `Result`/`match`/`try` per ADR 0007.
> Everything else — `when`,
> async tasks,
> the scientific calculator — is designed but **not yet implemented**.
> Do not rely on this for anything real yet.

## Try it

```sh
cargo run -- run examples/hello.tc
# Jason
# 14
# 15

cargo run -- check examples/hello.tc  # check only, quiet on success
cargo test                            # full test suite
```

`examples/hello.tc` is the first real program:

```text
define name = "Jason"
change score = 2 + 3 * 4
show(name)
show(score)
score = score + 1
show(score)
```

Output is `show(...)` (ADR 0002). Every successful version is
tagged on GitHub (`v0.1.0`, `v0.2.0`, …) once it is CI-green on
Linux/Windows and device-verified in Termux. Beginner-friendliness is decided
by Jason and Muse against stated principles, with no outside help;
the vision — simple to mammoth, calculator to game design, keeping
security, speed and beginner-friendliness — is ADR 0003, and Windows
x86-64 is a first-class target alongside Linux (ADR 0004).

Malformed programs produce a located diagnostic, never a crash:

```text
error[TC001]: unexpected character `&`
 --> bad.tc:1:8
  |
1 | show(2 & 3)
  |        ^
```

## Layout

| Path | Purpose |
| --- | --- |
| `crates/tango-syntax` | Lexer, parser, AST, diagnostics (stable codes TC001…) |
| `crates/tango-semantics` | Name resolution, mutability and type checking (TC2xx) |
| `crates/tango-runtime` | Interpreter and the `Host` interface to the outside world |
| `crates/tango-cli` | The `tango` command (`run`, `check`) |
| `examples/` | Example `.tc` programs |
| `docs/spec/` | Language specification as it is settled |
| `docs/decisions/` | Architecture decision records |
| `docs/usability/` | Beginner usability test plans and results |

There are **no external dependencies**. The first slice is standard-library
Rust only, to keep Termux builds lean and fast.

## Design principles (from the v0.2 guide)

- Beginner-friendly does not mean English-like. Keywords so far:
  `define` (immutable), `change` (mutable), `show` (output),
  `function`, `if` (condition), `when` (event subscription),
  `prepare`/`start`/`await` (tasks).
- Async is a core language feature, designed early, built in slices.
- Performance order: runtime speed, then security, then safety, then
  compiler performance, then start-up. Security and safety are never
  traded away for speed.
- First application: a scientific calculator, engine first.
- Open source under the [MIT licence](LICENSE).
- Work happens ad hoc, in small tested slices. Success is measured on
  all of: time-to-first-program, build speed, code readability, and
  completing the calculator.

## Inspiration

TangoCode takes inspiration from
[Sprout](https://github.com/TangoSplicer/sprout-app) — start from an idea,
keep the user in control of explicit source, validate before running,
learn by doing — but reuses none of its code.
