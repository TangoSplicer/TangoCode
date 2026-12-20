# Roadmap to TangoCode 1.0 — stability phase

Started 18 Dec 2026 at Jason's direction, after v0.100.0 Breakout
(device-verified). Jason: finish implementing, get the language to
stable ground, reduce reliance on other languages, adequate testing
across all areas. Jason also said **no to 1.0 yet** — realistically
not there. This file is the cut line that stops "finish" sprawling
forever: 1.0 means the **Must** list below is done and proven;
anything not on it is after 1.0 by default.

Order is binding (ADR 0022): **stable language first, testing woven
in, less reliance last where possible.** Self-hosting an unstable
language means rewriting twice.

## Audit at 0.100.0 (evidence, not memory)

Core: 4 Rust crates, zero external dependencies, 127 tests
(syntax 32, semantics 28, runtime 50, CLI 17) + 9 shell tests.
Proofs done: calculator, notes app, Android APK (own Kotlin host,
consistent signing, update-over), Breakout 2D (drag + sound).

| Area | State at 0.100 | Gap |
|---|---|---|
| Inference | Local `define`/`change` infer from first value; annotations checked | Function/closure params + returns always explicit; no private-function inference; no `Function<...>` annotation; empty list/map need expected type and context does not propagate everywhere (e.g. map values) |
| Equality | Int/Text/Bool/List/Map/Record + numeric mixes | Result/Option/Angle/Duration rejected by semantics though runtime could compare them; nested function/task equality silently always-false. **Fixed 0.101.0** |
| Modules | `use "file.tc"`, `public`, cycles/limits/clash diagnostics, stdlib namespaces (`use stdlib text`) | User modules flat-named only (no `helpers.double`); no `public define` constants; no re-export; no parent-directory imports; no packages/versioning |
| Errors | TC001–TC019, TC101–TC109, TC201–TC229; plain teaching wording; golden table (25 cases) | TC217/TC218/TC221/TC226 are retired experimental codes kept only for `explain`; no single diagnostic catalogue/spec; wording consistency unaudited across all codes; first-error-only |
| Comments | `#` and `//` both lex | Locked 0.111.0 ADR 0027: both, `#` taught first (Jason 20 Dec) |
| Stdlib | In TangoCode: text, collections, maths, screen, game, demo | Small and Int-heavy (collections helpers are `List<Int>` only — no generics); Option unused in stdlib; `first`/`last`/`remove` return Result, not Option; no dates/JSON/random; demo not a namespace |
| Testing | Table-driven batches, malformed-input table, golden diagnostics, async/session/shell tests, CI Linux x86-64+ARM64/Windows/Android-target/APK | **No fuzz/property tests**; examples (13 files) not run in CI except `add.tc`; shell tests CI-only (no local GTK); Android host Kotlin untested except by device; async tests use real short waits (no deterministic scheduler); coverage unmeasured |
| Reliance | Stdlib + proof apps + formatter/test tools in TangoCode; core zero-dep Rust | Compiler/interpreter/CLI Rust; desktop wry+tao; Android Kotlin/JNI + JS canvas/page glue; Gradle/cargo-apk build chain |
| Language surface | Result/Option/match/try, records, closures, async prepare/start/stop/await, when, allow files | No dynamic objects/`?.`; no user generics; no user overloads (parked); expression-`if` only as final if/else; memory collector undecided; total heap budget open; symlink sandbox untested |

## Must for 1.0 (the cut line)

Language stability — semantics frozen and written down:
- [x] Language spec document (0.110.0 docs/spec/language.md): grammar, types, every word, every
      diagnostic code with example. Guide v0.3 refreshed to match.
- [x] Comment spelling decided by Jason (0.111.0, ADR 0027):
      both `#` and `//`, `#` taught first, locked.
- [x] Equality complete and consistent (0.101.0; verified 0.110.0:
      map/record order fixed, every value type table-tested,
      nested Int/Decimal mixing is TC204 by spec).
- [x] Inference decision (0.105.0, ADR 0024): private-function inference and/or
      `Function<...>` annotation — build it or explicitly defer
      past 1.0 in an ADR. Empty-collection context propagation
      fixed or documented as a rule with teaching diagnostics.
- [x] Module story decided for 1.0 (0.104.0, ADR 0023): public
      define constants, opt-in `use ... as name` namespaces
      (flat use unchanged), parent imports tested, no re-export;
      packages/registry stay after 1.0 unless the scale proof
      demands them.
- [x] Error consistency pass (0.103.0 catalogue/explain/docs/spec test; wording audited plain): every TC code reachable, worded in
      one plain sentence, catalogued, golden-tested; retired
      codes marked retired.
- [x] Stdlib minimum (0.106.0, ADR 0025): Option used where it fits (or ADR why not),
      collections helpers not Int-only where generics allow, each
      stdlib module example-tested.
- [x] Security/safety bounds stated and tested (0.107.0, ADR 0026): fuel, memory,
      path sandbox incl. symlinks, no panic on malformed input,
      never panic across JNI.

Testing adequacy:
- [x] Fuzz/property harness (0.102.0) for lexer/parser (deterministic seed,
      no new dependency unless justified) + malformed corpus.
- [x] Every example (0.102.0; proof apps device/CI) and proof app runs in CI with expected output.
- [x] Coverage measured (0.110.0, docs/coverage.md: 81.4% lines,
      CLI main 42.5% riskiest); riskiest paths closed (CLI branch
      tests) or accepted in writing (shell/Android, async timing).
- [x] Shell/Android: shell tests green in CI every slice
      (evidence through CI #490 at 0.113.0); device proof rule
      refined by Jason 20 Dec: APK check for shell/Android
      slices and the final 1.0 gate, language-only slices
      Termux+probe. Final gate APK still owed below.

Less reliance (only on the frozen language):
- [x] Tools in TangoCode where they pass the same tests
      (0.111.0: `tango format` runs embedded tools/format.tc,
      blank lines collapsed to one; `tango test` report wording
      from embedded tools/test.tc; same CLI tests plus new cases.
      Running the tested program stays host work — no eval).
- [x] Compiler front end (lexer/parser) in TangoCode behind the
      same test suite (0.112.0, ADR 0028: tools/frontend.tc,
      canonical tokens+AST+error-code parity vs Rust on all
      28 repo .tc files incl. itself + valid/invalid/soup
      tables, 133 cases; Rust remains the bootstrap that runs
      programs, spans/wording/speed and depth 65-128 are
      named gaps, checker/runtime stay Rust). Stage 1
      super-hardening done 0.113.0 (ADR 0029): code+span+
      message parity, unicode TC001 parity, \r escape,
      300 soup, round-trip, speed measured; depth gap
      accepted/boundary-tested. Checker/runtime migration
      after 1.0 (Jason, 20 Dec).
- [x] Shell glue shrunk to the narrow boundary (ADR 0018;
      0.111.0 calculator page generated by running
      apps/calculator/screen.tc through stdlib screen
      display/status/keypad words; Rust keypad/page copy removed,
      only sanitised status is substituted).

Release gate:
- [ ] 1.0 only when Must list is checked, CI green on final head,
      Jason device-verified, records current. Tagging rule unchanged.
      1.0.0 candidate prepared (ADR 0030 gate audit): awaiting
      push, CI, Jason final APK check and Jason call. Not tagged.

## Should (only if a Must item needs it)

- Deterministic async scheduler/clock for tests.
- Bytecode VM **only if** measured frame/benchmark numbers demand.
- Large multi-module scale proof app (also tests module story).
- Breadcrumb keep/remove decision; keystore backup confirmed.

## Explicitly after 1.0 (parked, do not build early)

3D, package registry, dynamic objects/`?.`, user generics beyond
stdlib need, user overloads, native compilation/JIT, hot reload,
AI-native compilation, CLA (flag before any outside contribution),
trademark, licence change.

## First slice

0.101.0: Result/Option/Angle/Duration equality by contents,
recursively; functions/tasks/Unit (even nested) are a type error
instead of always-false. Semantics + runtime table tests.
