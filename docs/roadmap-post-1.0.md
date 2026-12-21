# Roadmap after TangoCode 1.0

Written 20 Dec 2026 from the pre-v1 audit
(`docs/reviews/2026-12-20-pre-v1-audit.md`: GO, no Blockers) and
Jason's direction that day: Stage 1 front-end super-hardening before
1.0, checker/runtime migration after 1.0, APK checks only for
shell/Android-affecting slices plus release gates. Revised later on
20 Dec at Jason's direction to fold every open item into a phase,
add advanced maths for physics-based work, widen the 2D-game scope,
plan asset support/management for later, and make full-coverage
testing a standing programme rather than a one-off measurement. This file replaces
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
7. **Full coverage is a ratchet, not a snapshot.** Every phase
   raises measured coverage and leaves no new untested path behind;
   see the coverage programme below. A percentage alone never
   proves correctness — parity, property, fuzz and device evidence
   still count separately.

## Full-coverage testing programme (all phases)

Baseline: 81.4% lines at 0.110.0 (`docs/coverage.md`), CLI main
the named risk at 42.5% before its branch tests. Target, in order:

- [ ] **Measure properly**: line **and** branch coverage per crate
  and per file in CI (`tools/coverage.sh` extended), published in
  `docs/coverage.md` each phase; test-code lines excluded or
  reported separately so the figure cannot flatter itself.
- [ ] **Close the core**: 100% of reachable lines/branches in
  `tango-syntax`, `tango-semantics` and `tango-runtime`, or a
  written, dated exception per unreachable/defensive branch
  (panic-audit invariants named, not silently excluded).
- [ ] **Close the edges**: CLI main, shell (`shell/src/lib.rs`),
  Android Kotlin host and JNI boundary get unit/instrumented tests
  in CI — today shell proof is CI-compile + Jason's device, and the
  Kotlin host is device-only. Local shell compile (no GTK on the
  VM) either fixed or its CI substitute documented as the rule.
- [ ] **Cover the TangoCode itself**: every stdlib module, tool
  (`frontend.tc`, `format.tc`, `test.tc`, later checker/runtime),
  example and proof app executed in CI with expected output;
  front-end/checker parity corpora grow with every diagnostic code.
- [ ] **Beyond lines**: seeded fuzz/property suites for lexer,
  parser, checker and runtime values; malformed-input corpus;
  round-trip (parse → emit → parse) and determinism checks;
  mutation testing spot-checks on the riskiest modules so tests
  are proven able to fail.
- [ ] **Gate it**: CI fails on coverage regression below the last
  recorded figure per crate; each phase exit gate restates the new
  numbers. Async determinism (Phase 1) is a prerequisite for
  trusting the runtime numbers.


## Phase 1 — finish the self-hosting spine (v1.1)

The audit's top two items, in Jason's chosen order.

- [x] **Checker in TangoCode** (`tools/checker.tc` or similar):
  scopes, inference, explicit function contracts (ADR 0024),
  Result/Option exhaustiveness, equality rules — parity-tested
  against `tango-semantics` on the existing valid/invalid tables
  plus seeded soup, same code+span+message standard as the front
  end (ADR 0029). Rust checker remains the one that runs until
  parity holds across the whole corpus.
- [x] **Iterative parser**: close the depth gap (63 → Rust's 127
  parens, blocks and `List<...>` likewise) by removing recursion
  from the deep paths in `tools/frontend.tc`; boundary tests move
  to the Rust limits. This unblocks trusting the TangoCode front
  end on hostile input.
- [x] **Front-end speed, measured**: profile self-parse, cut the
  hot paths (text scanning, list copying), re-measure against the
  ADR 0029 numbers. No switch-over claim until a stated budget is
  met on Jason's phone, not just the build VM.
- [x] **Deterministic async tests**: scheduler/clock injection so
  `prepare`/`start`/`stop`/`await` and `when` timers test without
  real waits; removes the one observed flaky runtime test class
  (0.111.0, cause unverified) instead of tolerating it.

Exit gate: implemented locally 1.1.0 ADR 0031; CI + Jason Termux owed, depth blocks 100 not Rust-unlimited, checker single-file, phone speed unverified.

## Phase 2 — runtime migration and memory decision (v1.2)

- [x] **Runtime in TangoCode** behind the same test suite:
  interpreter semantics first (values, copy-on-write lists, fuel,
  depth and per-value memory caps from ADR 0026 must survive the
  move unchanged). Host keeps: file sandbox enforcement, `ask`
  input, timers, JNI/shell boundary.
- [x] **Memory model decision (ADR)**: total-heap budget and
  collector choice (tracing GC vs reference counting + cycles),
  tested against closures, async tasks, subscriptions and game
  frame budgets. Open since before 1.0; decide before the runtime
  move hardens around an accident.
- [x] **CLI host shrink**: command logic into TangoCode tools where
  the same CLI tests pass (formatter/test runner pattern, 0.111.0);
  Rust keeps process, filesystem and terminal edges.
- [x] **Shell glue audit**: re-check ADR 0018 narrow boundary after
  the runtime move; calculator/Breakout pages generated from
  `screen.tc`, no Rust/JS drift; breadcrumb keep/remove decision
  (Jason's call, open since 0.96.0) settled here at the latest.

Exit gate: implemented locally 1.2.0 — runtime.tc parity 72 cases
(exclusions/caps named, Rust still runs programs, so end-to-end
switch-over not claimed), memory ADR + aggregate TC108 wired,
CLI wording in TangoCode, shell audit + breadcrumb stage/panic.
CI + Jason Termux + Breakout APK regression owed (shell changed);
breadcrumb keep/remove remains Jason's call.

## Phase 3 — everyday completeness (v1.3) — done 1.3.0 local, CI/device owed

Shipped: physics/json(flat)/dates/random stdlib in TangoCode + everyday example; scale proof apps/scale; packages not demanded + inference re-deferred (ADR 0033); module-error attribution + explain hint, first-error-only stays. Units/3D/complex/nested-JSON not built — named gaps, revisit on demand.

Stdlib and tooling gaps the audit named, smallest first.

- [x] **JSON, dates, random** as stdlib modules in TangoCode,
  example-tested like the rest (ADR 0025 pattern: Option for simple
  absence, Result where a reason matters). Random seeded/deterministic
  option for tests and games.
- [x] **Advanced maths for physics** (`stdlib/maths.tc` extended,
  new `stdlib/physics.tc`, in TangoCode, example-tested):
  2D/3D vectors and matrices, transforms, interpolation/easing,
  numeric derivative/integral and equation solving, complex
  numbers if real code demands; physics quantities with units
  checked like `Angle`/`Duration` (length, mass, velocity,
  acceleration, force, energy — no silent unit mixing, exact
  Decimal where it fits, explicit Float64 where speed needs it);
  motion integration (semi-implicit Euler, RK4), gravity, springs,
  friction, restitution, torque/angular motion, collision
  geometry (circle/rectangle/polygon, ray casts). Deterministic
  mode so simulations and games replay identically; benchmarks
  recorded before any speed claim.
- [x] **Scale proof**: large multi-module application (the fourth
  proof gate) — also the evidence for whether packages are needed.
- [x] **Packages**: only what the scale proof demands; local-first,
  no registry until a real need, security design before any
  fetching (capabilities, no silent network).
- [x] **Private-function inference** revisit (deferred past 1.0 in
  ADR 0024): build only if real code shows the explicit-contract
  cost; otherwise re-defer in writing.
- [x] **Diagnostics polish**: first-error-only is the current rule;
  consider multi-error reporting for `tango check` if beginners
  trip on fix-one-rerun cycles. Wording stays one plain sentence.

## Phase 4 — complete switch-over (Jason, 21 Dec 2026)

Jason shifted the old Phase 4 onwards later and ordered the
switch-over completed now: the TangoCode front end, checker and
runtime (`tools/runtime.tc`, containing the lexer/parser/checker
copies) actually run user programs; Rust shrinks to a thin host.
Rust does not reach zero (ADR 0013): the bootstrap interpreter
executes the embedded TangoCode runtime, and the host keeps
process/filesystem/terminal edges, the file sandbox and consent,
module-source supply, timers/threads behind async, and the
shell/WebView/JNI/signing boundary. No Rust fallback runs a user
program.

- [x] **Runtime completeness**: modules/stdlib loading with
  privacy/namespaces/attribution, Float64/Angle/Duration and the
  maths builtins, host `ask`/files, async `prepare/start/stop/
  await` and `when`, session taps — no `TC109` unsupported paths
  for the supported language.
- [x] **Host protocol**: bundle/module supply, framed output and
  structured diagnostics (file/line/col/message, exit codes),
  user ask/file forwarding with consent and sandbox enforced
  host-side, persistent session tap loop.
- [x] **Entry points switched**: `tango run/check` and every CLI
  path that runs a user program, plus shell `Session`
  (calculator/Breakout), go through the TangoCode runtime.
- [x] **Caps and performance stated honestly**: interpreted caps
  match the Rust-era limits; host limits for the embedded
  runtime are scaled so they do not bind first; meta-circular
  speed measured (startup, loop, append, Breakout frame) and
  recorded, not claimed away.
- [x] **Full testing**: corpus execution through the TangoCode
  runtime (examples/apps/stdlib/tools), parity tables grown for
  modules/float/host/async/session/diagnostics, existing core +
  shell suites, coverage gate, fuzz/property kept.

Implemented 1.4.0 (ADR 0034), hardened 1.4.1 (release .so, background worker, coalescing) and 1.4.2 (frame/drag alternation, syntax coverage); head 550255b, CI #564 green, Jason Termux (syntax 39, tango 1.4.2) + APK perfect 21 Dec 2026, v1.4.2 tagged Latest. Phase 4 exit gate met — a user program's parse, check and execution are all
TangoCode; Rust code paths that ran user programs are bootstrap
only and named as such; CI green and Jason device-verified
(Termux + APK, shell touched).

## Phase 5 — 2D games, widened (later; was Phase 4)

Breakout proved the canvas boundary; this phase makes 2D a real
scope, not one proof. Game logic stays in TangoCode; the shell
keeps validating every draw/input command (no script injection),
and each slice that touches the shell gets Jason's APK check.

- [ ] **Loop and timing**: fixed-timestep update with measured
  frame budget (today a 20fps timer slice; 60fps only when
  measured on Jason's phone), pause/resume, deterministic replay
  from recorded inputs + seeded random.
- [ ] **Input**: keyboard, mouse, touch drag/tap (have), multi-touch
  and gamepad where the host allows; input as plain values/events
  in the `when` style, no raw host objects.
- [ ] **Drawing**: sprites and sprite animation, tilemaps, camera
  (scroll/zoom), layers, particles, text/fonts, shapes beyond
  rectangle/circle — all through validated draw commands.
- [ ] **World**: scenes/screens, entities and state management,
  collision detection/response built on the Phase 3 physics maths,
  simple rigid-body motion, save/load of game state through the
  `allow files` sandbox.
- [ ] **Sound**: beyond `beep` — tone sequences/effects with
  validated parameters; sampled audio waits for assets (Phase 7).
- [ ] **Proof games**: at least two more genres end-to-end on
  Android (e.g. top-down or platformer and a puzzle game) with
  frame-time numbers recorded; a game that only runs in tests
  does not count.

Exit gate: a new 2D game can be written in TangoCode alone —
loop, input, drawing, physics, sound, save — and runs on the
phone at a measured, stated frame rate.

## Phase 6 — developer experience (later; was Phase 5)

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

## Phase 7 — assets, performance and v2 candidates (later; was Phase 6)

### Assets and asset management (later, by design)

Deliberately after the 2D scope works with drawn shapes, so the
asset system serves real games instead of guessing:

- [ ] **Asset types**: images/sprites, sprite atlases, audio,
  fonts and data files (levels, maps) declared in a plain manifest;
  loading by name from TangoCode, missing/corrupt asset is a
  `Result` failure value, never a crash.
- [ ] **Management**: import/validate/optimise tooling in
  TangoCode where possible, content hashing and versioning,
  size budgets, duplicate detection, licence/attribution record
  per asset.
- [ ] **Packaging**: assets bundled into the Android APK and
  desktop build, loaded through the same sandbox rules as
  `allow files` (no path escape, bounded sizes, ADR 0026);
  assets are data only — never executable code, no silent network
  fetching.
- [ ] **Development loop**: hot reload of changed assets in dev
  builds only, cache invalidation by hash, deterministic builds
  (same inputs, same bundle).

### Performance, only if measured

- [ ] **Bytecode VM** if frame/benchmark numbers demand it
  (Breakout is a 20fps timer slice today; measure before claiming
  60fps headroom or needing a VM).
- [ ] **3D** only after the Phase 5 2D scope is genuinely good
  and measured; its own ADR and proof gate.
- [ ] **User generics / overloads / dynamic objects (`?.`)**: parked
  since before 1.0; each needs its own ADR and real-code demand,
  not symmetry for its own sake.
- [ ] **Native compilation/JIT, hot reload, AI-native compilation**:
  explicitly parked; revisit only with evidence.

## Open-items register (everything open, and where it lands)

Nothing open lives only in chat or memory; each item has a phase
or a named trigger. New opens get a row here the day they appear.

| Open item | Lands |
|---|---|
| Checker/runtime/CLI still Rust bootstrap | Phases 1–2, parity-gated |
| Front-end depth 63 vs Rust 127; self-parse speed ~2.05s | Phase 1 |
| Async tests use real waits; one flaky test, cause unverified | Phase 1 |
| Total-heap budget; memory collector (GC vs refcount+cycles) | Phase 2 ADR |
| Breadcrumb keep/remove (Jason's call, since 0.96.0) | Phase 2 at latest |
| Shell local compile (no GTK); Kotlin host device-only proof | Coverage programme |
| No JSON/dates/random; no network or FFI | Phase 3 (network/FFI only with security design + real demand) |
| Packages/registry | Phase 3, only if scale proof demands |
| Private-function inference deferred (ADR 0024) | Phase 3 revisit |
| First-error-only diagnostics | Phase 3 polish |
| No LSP/debugger; formatter blank-lines only | Phase 6 |
| Bytecode/native/JIT/hot reload/AI-native compilation | Phase 7, measured demand only |
| User generics/overloads/dynamic objects (`?.`) | Phase 7, own ADR + real-code demand |
| Keystore/password backup unconfirmed (Jason; never in chat) | Standing — losing it ends update-over installs |
| CLA parked (Jason, 13 Dec); MIT now, money later | Standing — flag before any outside contribution |
| Tag cleanup / milestones-only from 1.0 undecided | Standing — delete nothing without Jason's say-so |
| CI #365 `BadPaddingException` cause unverified | Standing — signing works; do not claim the `GITHUB_ENV` export as proven fix |
| Memory Room 0.106–1.0 nodes skeletal/unverified | Standing — verify/supersede before claiming records fully current |

## What "done" means per phase

Same as 1.0: Must items checked against evidence, CI green on the
final head, Jason device-verified where the slice touches the
device, coverage numbers restated and not regressed,
CURRENT-STATE/reference/protocol/Memory Room updated and read back
before reporting — not claimed from intention.
