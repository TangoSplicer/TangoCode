# TangoCode

A general-purpose, beginner-approachable but advanced-capable programming
language for scripting, Linux desktop software and — later — Android
applications. Development is Termux-first; the compiler and runtime are
written in Rust; the interpreter comes first, a bytecode engine later,
native compilation only if measurements justify it.

> **Status: early development, Work orders 0–1.** What exists today is a
> tiny executable slice, not the language described in the design guide.
> A program is currently one integer expression using integer literals,
> `+` and parentheses. Everything else — `define`/`change`/`function`,
> `if`/`when`, async tasks, the scientific calculator — is designed in
> the guide but **not yet implemented**. Do not rely on this for anything
> real yet.

## Try it

```sh
cargo run -- run examples/add.tc
# 9

cargo run -- check examples/add.tc   # parse only, quiet on success
cargo test                           # full test suite
```

`examples/add.tc` contains `2 + 3 + 4`. The CLI prints the value of the
program expression. There is deliberately no output keyword yet: new
syntax goes through beginner usability tests before it is chosen
(see `docs/usability/`).

Malformed programs produce a located diagnostic, never a crash:

```text
error[TC001]: unexpected character `&`
 --> bad.tc:1:3
  |
1 | 2 & 3
  |   ^
```

## Layout

| Path | Purpose |
| --- | --- |
| `crates/tango-syntax` | Lexer, parser, AST, diagnostics (stable codes TC001…) |
| `crates/tango-runtime` | Interpreter and the `Host` interface to the outside world |
| `crates/tango-cli` | The `tango` command (`run`, `check`) |
| `examples/` | Example `.tc` programs |
| `docs/spec/` | Language specification as it is settled |
| `docs/decisions/` | Architecture decision records |
| `docs/usability/` | Beginner usability test plans and results |

A `tango-semantics` crate (scopes, types) joins when Work order 2 adds
bindings and functions; an empty crate now would be an architectural
promise with nothing in it.

There are **no external dependencies**. The first slice is standard-library
Rust only, to keep Termux builds lean and fast.

## Design principles (from the v0.2 guide)

- Beginner-friendly does not mean English-like. Agreed keywords so far:
  `define` (immutable), `change` (mutable), `function`, `if` (condition),
  `when` (event subscription), `prepare`/`start`/`await` (tasks).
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
