# Coverage — measured Phase 1 (20 Dec 2026)

Method: `RUSTFLAGS="-C instrument-coverage" cargo test
--all-targets` (147 core tests), profraw merged with
llvm-profdata, reported with llvm-cov (LLVM 23 on the build
VM; no cargo-llvm-cov installed, no new dependency added).
Reproduce with `sh tools/coverage.sh`; gate with
`sh tools/coverage.sh --check`, which CI runs on every push
(llvm-tools-preview component). Files under `tests/` are
excluded; line coverage still includes inline
`#[cfg(test)]` code inside each crate's lib.rs, so
production-only coverage is lower than these figures; they
are a floor for finding risk, not a quality claim. Branch
coverage needs a nightly rustc
(`-Z coverage-options=branch`), so on stable the gate uses
lines and regions; regions are the finer-grained signal
available.

| File | Lines | Line cover | Region cover |
|---|---|---|---|
| crates/tango-cli/src/main.rs | 366 | 76.2% | 75.0% |
| crates/tango-semantics/src/lib.rs | 2361 | 97.7% | 94.9% |
| crates/tango-syntax/src/lib.rs | 2099 | 84.4% | 86.5% |
| crates/tango-runtime/src/lib.rs | 4698 | 89.7% | 87.5% |
| Total (excl. tests/ files) | 9524 | 90.0% | 88.5% |

Previous measure (0.110.0, 140 tests, CLI tests file
included in the total): 81.4% lines overall, CLI main
42.5% before its branch tests.

## The gate

`tools/coverage-baseline.txt` records a line and region
floor per crate file and for the total, set 0.5 points
under the measurement above so platform noise does not
flake CI. `sh tools/coverage.sh --check` fails if any file
or the total drops below its floor, or a baselined file
vanishes from the report. When coverage improves, raise
the floors from a fresh measured run and update this file
in the same change; never lower a floor without recording
why here. This is the roadmap's coverage ratchet: every
phase raises measured coverage and leaves no new untested
path behind. A percentage alone never proves correctness —
parity, property, fuzz and device evidence count
separately.

## Riskiest untested paths, and what was done

1. **CLI command branches** — was 42.5% at 0.110.0; the
   `coverage_riskiest_cli_paths` end-to-end test (help
   words, unknown platform exit 2, new/clash/bad name, menu
   explain/typo/unknown, scratchpad good+bad line, fix
   clean/auto-fix/unfixable/missing, test pass/fail/missing)
   took it to 76.2%. Still untested by design: `watch`
   (infinite loop), a real `build for` cargo invocation,
   `benchmark` timing output.
2. **Shell/Android host** — not in this measure at all:
   shell crate cannot compile on the build VM (no
   GTK/WebKitGTK) and Kotlin/JNI is CI-compile + Jason
   device proof only. Accepted in writing: shell unit tests
   run in CI every slice and the APK
   install-over/open/tap/drag check is the per-release
   rule; that is regression proof, not feature proof.
3. **Async timing** — closed in Phase 1:
   `run_source_deterministic` gives tests a virtual clock
   and queued tasks (no threads, no real waits), and the
   async/event tests now assert exact tick counts and
   firing order under it. Two real-thread smoke tests
   remain (`closures_and_events_run`,
   `async_tasks_run_stop_and_await_once`) so the thread
   path itself stays covered.
4. **Semantics/syntax error branches (78–84%)** — mostly
   diagnostic wording variants; golden table (25),
   catalogue test (57 codes), fuzz (6000 cases) and
   malformed table cover the classes. Accepted; new codes
   must add golden cases. Syntax rose 80.5% → 84.4% with
   the Phase 1 depth-boundary parity cases.
5. **Runtime host edges** — file prompt agreement, ask EOF,
   session reset are tested; total-heap budget does not
   exist (per-value caps only, threat model). Accepted,
   named.

## 1.4.0 switch-over note (21 Dec 2026)

New file `crates/tango-runtime/src/driver.rs` (~1,900 lines
incl. 15 driver unit tests) is not yet in the baseline above:
the coverage gate was not re-measured for 1.4.0 locally
(meta-circular suite; CLI tests alone 26m36s release on the
build VM). CI runs the gate on push; floors must be raised
from that measured run and driver.rs baselined then. Until
then coverage for 1.4.0 is unverified, not claimed.

Coverage-gate fix (21 Dec 2026): lib.rs floors addressed by tests, baseline unchanged — 3 new tests cover Decimal/Value/Host units, bootstrap interpreter branches, sandbox/file built-ins and deterministic async. Gate re-measure owed in CI; local instrumented meta suite was pathological on the build VM and was killed, so no local percentage is claimed.

Syntax coverage fix (21 Dec 2026): tango-syntax floors
addressed by tests, baseline unchanged — 3 new table tests
(diagnostic/op/type/span units; valid constructs incl.
public record, Option/Task/Map/Result/namespace types,
prepare/start/stop/await/try, match block/record/namespace
patterns; 60+ error branches and deep not/call TC006).
Syntax-only local measure: 96.4% lines / 95.0% regions
(39 tests), above the 83.8/85.9 floors before other crates'
tests contribute. Full gate re-measure owed in CI.

Gate verified in CI (21 Dec 2026): run #564 on 550255b green
all jobs including Coverage gate, floors not lowered.
`driver.rs` is still not separately baselined in
`tools/coverage-baseline.txt` (no driver.rs floor line);
raise/baseline it from a fresh measured run at Phase 5 exit.
