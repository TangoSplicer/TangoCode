# Roadmap after TangoCode 1.0

Written 20 Dec 2026 from the pre-v1 audit
(`docs/reviews/2026-12-20-pre-v1-audit.md`: GO, no Blockers) and
Jason's direction that day: Stage 1 front-end super-hardening before
1.0, checker/runtime migration after 1.0, APK checks only for
shell/Android-affecting slices plus the 1.0 gate. This file replaces
the "after 1.0" parking list in `docs/roadmap-to-1.0.md` as the
working plan; that file stays as the record of how 1.0 was cut.

## Where 1.0 stands (audit evidence)

- Frozen language: spec `docs/spec/language.md`, both comment
  spellings with `#` taught first (ADR 0027), exact Decimal,
  Result/Option with exhaustive `match`, records, closures, modules
  with opt-in namespaces (ADR 0023), async
  `prepare`/`start`/`stop`/`await`, `allow files` sandbox
  (ADR 0026). 144 core tests (36/30/59/19), coverage 81.4% lines
  (`docs/coverage.md`).
- Proofs: calculator, notes app, Breakout 2D on Android (own Kotlin
  host, consistent signing, update-over), desktop shell wry+tao.
- In TangoCode already: stdlib (text/collections/maths/screen/game),
  proof apps, `tango format`/`tango test` wording (0.111.0),
  lexer+parser `tools/frontend.tc` at code+span+message parity with
  Rust on 387 cases (ADR 0028/0029).
- Still Rust/bootstrap: checker (`tango-semantics`), runtime
  (`tango-runtime`, tree-walking interpreter), CLI host, desktop
  wry+tao, Android Kotlin/JNI + JS canvas glue. Core crates have
  zero external dependencies; shell carries the dependencies.
- Accepted gaps named by the audit (Major, none blocking):
  front-end nesting depth (63 parens/32 blocks/31 `List<...>` vs
  Rust 127, clean TC006 beyond, never a crash) and self-parse speed
  (release ~2.05s); no total-heap budget and no memory-collector
  decision; async tests use real short waits; shell does not compile
  on the local VM (no GTK), CI + device are its proof; no network,
  JSON, dates, random or FFI in stdlib; no LSP, debugger or package
  registry; CLI main was the coverage risk (42.5%, branch tests
  added 0.110.0).

## Ordering rules (unchanged)

1. Fixes before queued work, always.
2. A piece moves into TangoCode only when it passes the same tests
   as the Rust it replaces (ADR 0013); Rust stays bootstrap until
   parity is proven, then shrinks. It never reaches zero: something
   must run the first copy, and host/security boundaries
   (sandbox, JNI, signing) stay in the host.
3. Hardening probes become permanent tests; report case counts.
4. Bytecode/native only if measured numbers demand it.
5. Plain words: simple, understandable, means what it does; discuss
   before adding a word that fits better elsewhere.
6. Tag a version only when CI-green and Jason device-verified where
   the slice needs it (APK for shell/Android slices and release
   gates; language-only slices Termux + probe).

## Phase 1 — finish the self-hosting spine (v1.1)

The audit's top two items, in Jason's chosen order.

- [ ] **Checker in TangoCode** (`tools/checker.tc` or similar):
  scopes, inference, explicit function contracts (ADR 0024),
  Result/Option exhaustiveness, equality rules — parity-tested
  against `tango-semantics` on the existing valid/invalid tables
  plus seeded soup, same code+span+message standard as the front
  end (ADR 0029). Rust checker remains the one that runs until
  parity holds across the whole corpus.
- [ ] **Iterative parser**: close the depth gap (63 → Rust's 127
  parens, blocks and `List<...>` likewise) by removing recursion
  from the deep paths in `tools/frontend.tc`; boundary tests move
  to the Rust limits. This unblocks trusting the TangoCode front
  end on hostile input.
- [ ] **Front-end speed, measured**: profile self-parse, cut the
  hot paths (text scanning, list copying), re-measure against the
  ADR 0029 numbers. No switch-over claim until a stated budget is
  met on Jason's phone, not just the build VM.
- [ ] **Deterministic async tests**: scheduler/clock injection so
  `prepare`/`start`/`stop`/`await` and `when` timers test without
  real waits; removes the one observed flaky runtime test class
  (0.111.0, cause unverified) instead of tolerating it.

Exit gate: checker parity green in CI, depth boundaries equal to
Rust, async suite deterministic, records current.

## Phase 2 — runtime migration and memory decision (v1.2)

- [ ] **Runtime in TangoCode** behind the same test suite:
  interpreter semantics first (values, copy-on-write lists, fuel,
  depth and per-value memory caps from ADR 0026 must survive the
  move unchanged). Host keeps: file sandbox enforcement, `ask`
  input, timers, JNI/shell boundary.
- [ ] **Memory model decision (ADR)**: total-heap budget and
  collector choice (tracing GC vs reference counting + cycles),
  tested against closures, async tasks, subscriptions and game
  frame budgets. Open since before 1.0; decide before the runtime
  move hardens around an accident.
- [ ] **CLI host shrink**: command logic into TangoCode tools where
  the same CLI tests pass (formatter/test runner pattern, 0.111.0);
  Rust keeps process, filesystem and terminal edges.
- [ ] **Shell glue audit**: re-check ADR 0018 narrow boundary after
  the runtime move; calculator/Breakout pages generated from
  `screen.tc`, no Rust/JS drift; breadcrumb keep/remove decision
  (Jason's call, open since 0.96.0) settled here at the latest.

Exit gate: a program runs end-to-end through TangoCode front end +
checker + runtime with Rust as thin host only, same 144+ tests
green, Breakout APK regression passed.

## Phase 3 — everyday completeness (v1.3)

Stdlib and tooling gaps the audit named, smallest first.

- [ ] **JSON, dates, random** as stdlib modules in TangoCode,
  example-tested like the rest (ADR 0025 pattern: Option for simple
  absence, Result where a reason matters). Random seeded/deterministic
  option for tests and games.
- [ ] **Scale proof**: large multi-module application (the fourth
  proof gate) — also the evidence for whether packages are needed.
- [ ] **Packages**: only what the scale proof demands; local-first,
  no registry until a real need, security design before any
  fetching (capabilities, no silent network).
- [ ] **Private-function inference** revisit (deferred past 1.0 in
  ADR 0024): build only if real code shows the explicit-contract
  cost; otherwise re-defer in writing.
- [ ] **Diagnostics polish**: first-error-only is the current rule;
  consider multi-error reporting for `tango check` if beginners
  trip on fix-one-rerun cycles. Wording stays one plain sentence.

## Phase 4 — developer experience (v1.4)

- [ ] **LSP** on the TangoCode front end + checker (diagnostics,
  hover types, go-to-definition) once both are parity-proven —
  building it earlier means building it twice.
- [ ] **Debugger**: breakpoints/step/inspect over the interpreter;
  design against the fuel/depth machinery already present.
- [ ] **Proper formatter**: indentation-aware, beyond 0.111.0
  blank-line collapsing; round-trip property tests reuse the
  ADR 0029 harness.
- [ ] **Guide refresh**: guide v0.4 from the frozen spec + whatever
  Phases 1–3 changed; examples all CI-run as now.

## Phase 5 — performance, only if measured (v2 candidates)

- [ ] **Bytecode VM** if frame/benchmark numbers demand it
  (Breakout is a 20fps timer slice today; measure before claiming
  60fps headroom or needing a VM).
- [ ] **Richer 2D** (sprites, tilemaps, more input) on the existing
  canvas boundary; 3D only after 2D is genuinely good.
- [ ] **User generics / overloads / dynamic objects (`?.`)**: parked
  since before 1.0; each needs its own ADR and real-code demand,
  not symmetry for its own sake.
- [ ] **Native compilation/JIT, hot reload, AI-native compilation**:
  explicitly parked; revisit only with evidence.

## Standing open items (not versioned)

- Keystore/password backup confirmation (Jason; losing it ends
  update-over installs). Never send either in chat.
- CLA parked (Jason, 13 Dec): flag before accepting any outside
  contribution; MIT now, money around the language later,
  trademark later still.
- Tag cleanup / milestones-only tagging from 1.0: Jason asked
  18 Dec, no decision yet; delete nothing without his say-so.
- CI #365 `BadPaddingException` cause unverified; signing works,
  do not claim the `GITHUB_ENV` export as the proven fix.
- Memory Room nodes for 0.106–1.0 were skeletal/unverified at the
  audit; verify/supersede before claiming records fully current.

## What "done" means per phase

Same as 1.0: Must items checked against evidence, CI green on the
final head, Jason device-verified where the slice touches the
device, CURRENT-STATE/reference/protocol/Memory Room updated and
read back before reporting — not claimed from intention.
