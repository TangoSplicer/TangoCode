# ADR 0028: Compiler front end in TangoCode, Rust bootstrap

Status: accepted 2026-12-20 (stability phase, ADR 0022;
self-hosting order ADR 0013).

`tools/frontend.tc` is a lexer and parser for the whole
language as spec'd in `docs/spec/language.md`, written in
TangoCode. It reads one file and shows either `error TCxxx`
or one canonical line with every token (kind and value) and
the full AST shape.

Parity is proven, not asserted: a permanent test compares
that canonical line against the Rust lexer/parser on all
28 `.tc` files in the repo (examples, stdlib, apps, tools —
including `frontend.tc` parsing itself), a 17-case valid
table, a 28-case invalid table naming each syntax error
code, and 60 deterministic token-soup cases: 133 cases.

The Rust front end remains the bootstrap that actually runs
programs. Nothing in the run path uses the TangoCode front
end yet, and no speed claim is made (self-parse takes
seconds in a debug build). Named parity gaps:

- Spans and diagnostic message wording: only the error code
  matches, not where it points or what it says.
- Nesting: the TangoCode parser caps expression depth at 64
  and block/type depth at 32 (interpreter call frames; 128
  overflowed the host stack in testing), where Rust allows
  128. Deeper input gets TC006 earlier here.
- Exotic unicode whitespace outside text: no carriage-return
  escape exists in the language yet, so a carriage return is
  recognised via `trim()`; other unicode whitespace would
  read as a newline here where Rust says TC001.
- Checker (semantics) and runtime stay Rust; this is the
  lexer/parser only.

Replacing the bootstrap needs those gaps closed or accepted
and a measured speed story; until then both front ends are
kept honest by the parity test on every slice.
