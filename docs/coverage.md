# Coverage — measured 0.110.0 (20 Dec 2026)

Method: `RUSTFLAGS="-C instrument-coverage" cargo test
--all-targets` (140 core tests at measure time, before the CLI
tests below), profraw merged with llvm-profdata, reported with
llvm-cov (LLVM 23 on the build VM; no cargo-llvm-cov installed,
no new dependency added). Reproduce with `tools/coverage.sh`
where llvm-cov/llvm-profdata exist. Line coverage includes test
code inside each crate's lib.rs, so production-only coverage is
lower than these figures; they are a floor for finding risk,
not a quality claim.

| File | Lines | Cover |
|---|---|---|
| crates/tango-cli/src/main.rs | 325 | 42.5% |
| crates/tango-semantics/src/lib.rs | 2361 | 78.1% |
| crates/tango-syntax/src/lib.rs | 2098 | 80.5% |
| crates/tango-runtime/src/lib.rs | 3385 | 86.9% |
| Total (incl. CLI tests file) | 8344 | 81.4% |

## Riskiest untested paths, and what was done

1. **CLI command branches (42.5%)** — guided menu choices,
   scratchpad, `new`, `fix`, `test`, `build for`, help words.
   Closed in 0.110.0: `coverage_riskiest_cli_paths` end-to-end
   test (help words, unknown platform exit 2, new/clash/bad
   name, menu explain/typo/unknown, scratchpad good+bad line,
   fix clean/auto-fix/unfixable/missing, test pass/fail/missing).
   Still untested by design: `watch` (infinite loop), a real
   `build for` cargo invocation, `benchmark` timing output.
2. **Shell/Android host** — not in this measure at all: shell
   crate cannot compile on the build VM (no GTK/WebKitGTK) and
   Kotlin/JNI is CI-compile + Jason device proof only. Accepted
   in writing: shell unit tests run in CI every slice and the
   APK install-over/open/tap/drag check is the per-release rule;
   that is regression proof, not feature proof.
3. **Async timing** — tests use real short waits, no
   deterministic scheduler (roadmap Should). Accepted for 1.0;
   stop/await/double-start/handler-fault paths are tested.
4. **Semantics/syntax error branches (78–81%)** — mostly
   diagnostic wording variants; golden table (25), catalogue
   test (57 codes), fuzz (6000 cases) and malformed table cover
   the classes. Accepted; new codes must add golden cases.
5. **Runtime host edges** — file prompt agreement, ask EOF,
   session reset are tested; total-heap budget does not exist
   (per-value caps only, threat model). Accepted, named.

Coverage is a finding tool here, not a gate: no percentage
target is set for 1.0, but this measure must be re-run and this
file updated when a Must slice changes the riskiest paths.
