# ADR 0030 — 1.0 gate audit

Date: 20 Dec 2026. Status: accepted/verified — gate met, v1.0.0 a28d8a3 CI green, Jason-verified, tagged Latest 20 Dec 2026 (supersedes 'candidate prepared, gate open' below).

Every roadmap Must item audited against evidence (not memory):
spec frozen, comments locked (ADR 0027), equality verified,
inference/modules/errors/stdlib/security decided and tested
(ADR 0023-0026), fuzz/examples/coverage done, tools and
lexer/parser in TangoCode (ADR 0028/0029 super-hardening),
shell glue shrunk, shell tests green in CI through #490
(0.113.0, Jason Termux-verified 144 core). APK rule refined by
Jason: shell/Android slices + final gate, not language-only.

Gate still owed, in order: push candidate, CI green on final
head, Jason installs APK over previous and checks Breakout,
Jason's call, only then tag v1.0.0 Latest. Records/Memory Room
updated by parent at report.

Accepted gaps, named not hidden: checker/runtime/CLI host and
desktop wry+tao / Android Kotlin glue stay Rust/host bootstrap
(checker/runtime migration after 1.0, Jason's choice); TangoCode
front-end nesting depth below Rust (clean TC006, ADR 0029);
no package registry/dynamic objects/user generics/overloads/3D
(after 1.0 list); breadcrumb keep/remove, keystore backup
confirmation and CLA remain open/parked decisions.
