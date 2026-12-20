# ADR 0029: Front-end super-hardening (Stage 1), depth gap accepted

Status: accepted 2026-12-20 (Jason chose Stage 1 now,
checker/runtime migration after 1.0; ADR 0022 order kept).

Stage 1 of the super-harden/minimise-Rust plan
(rust-minimise-plan.md beside CURRENT-STATE) hardens
`tools/frontend.tc` against the Rust front end, which stays
the bootstrap that runs programs.

Closed, with permanent parity tests (387 cases: 28 repo .tc
files incl. frontend.tc itself, 18 valid, 27 invalid,
6 unicode, depth boundaries, malformed UTF-8, 300 seeded
token-soup):

- Spans and wording: errors are now
  `error TCxxx at L:C <message>` and match the Rust
  Diagnostic code, line:column and message on the invalid
  table, the unicode table and all 300 soup cases.
  Interpolation inner errors keep Rust's inner-relative
  positions; structural interpolation errors point at the
  text token, as Rust does.
- Unicode whitespace: only space, tab, LF and CR are
  whitespace. NBSP, em-space, VT, FF and U+2028 outside text
  are TC001 at the same position with the same message as
  Rust; inside text they are ordinary characters. This
  needed a carriage-return escape, so `\r` is now a text
  escape alongside `\n \t \" \\` (TC011 wording updated).
- Soup: 60 → 300 deterministic cases, full
  code+span+message comparison, neither front end panics.
  Malformed UTF-8 never reaches either parser: the host
  read fails as a plain problem naming the file.
- Round-trip: every repo .tc file is re-emitted from the
  Rust AST, re-parsed by both front ends, and the canonical
  AST is identical (28 files, separate test).
- Speed measured, not claimed (build VM, 20 Dec 2026,
  frontend.tc parsing itself, 54,583 bytes, 3 runs each):
  debug 7.25-7.46s, release 2.05-2.06s; a one-line file
  0.027-0.029s debug, 0.012-0.013s release. That is proof
  speed, not run-path speed; nothing switches over on it.

Accepted gap, locked by boundary tests rather than hidden:

- Nesting depth. Rust allows 127 parentheses inside
  `show(...)` (TC006 at 128); the TangoCode parser accepts
  63 and gives a clean TC006 from 64, blocks to 32, types
  to 31 nested `List<...>`. Each level is interpreter call
  frames: 110-deep parentheses overflowed the 32MB host
  stack in probing, and block nesting hits the 256
  call-depth limit. Raising parity needs iterative parsing
  or a smaller interpreter frame; that is migration work
  (stages 2-4, after 1.0), not a cap tweak. Deeper input
  errors cleanly here where Rust accepts — named, tested,
  never a crash.

Checker and runtime stay Rust. Stages 2-4 (checker, CLI,
runtime in TangoCode) run after the 1.0 gate per Jason's
choice; the Rust floor (bootstrap, IO, timers, shell/JNI
host) does not go to zero.
