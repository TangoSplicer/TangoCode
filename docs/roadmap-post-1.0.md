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
Status 31 Dec 2026: 1.16.1 local, not pushed/tagged (CI #777 Windows shell save fix; 1.16.0 ADR 0045:
automatic saves, Orbitfall boundaries, FPS, Phase 6 bytecode
subset + corpus, Phase 7 GUI tree/keyboard, Phase 8 asset
hash/pipeline, 3D boxes/camera, Phase 9 connected plans
sandbox-gated). 1.15.1 pushed 81a9c57, CI #763 green, Jason
device-tested 31 Dec (numbered results in CHANGELOG tail);
v1.7.1 tagged Latest; 1.8.0-1.15.1 untagged. Phase status:
5 games proof (2.0 gate needs 1.16 device proof + phone fps
line + stability wording + tag call); 6 bytecode subset +
corpus landed, dedupe/production compiler open; 7 GUI
canvas-drawn not native, LSP/debugger/formatter/guide v0.4
open, sandbox super-hardening gates playground; 8 asset
pipeline landed, in-APK asset proof not device-proven; 9
connected plans only, no network execution, 3.0 gate open.
Deep-dive section below maps every finding.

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

Exit gate: met — v1.1.0 cfaa56f CI green, Jason Termux-verified, tagged Latest 20 Dec 2026 (ADR 0031 accepted/verified); depth blocks 100 not Rust-unlimited, checker single-file, phone speed unverified.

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
  `screen.tc`, no Rust/JS drift; breadcrumb keep decision (Jason 24 Dec 2026: keep permanently)
  (Jason's call, open since 0.96.0) settled here at the latest.

Exit gate: met — v1.2.0 1d53394 CI green, Jason-verified, tagged
Latest 20 Dec 2026; runtime.tc parity 72 cases, memory ADR 0032 +
aggregate TC108 wired, CLI wording in TangoCode. Breadcrumb
keep/remove remains Jason's call (overdue, audit recommends keep).

## Phase 3 — everyday completeness (v1.3) — done, v1.3.0 e127b36 tagged Latest 20 Dec 2026 (ADR 0033 accepted/verified)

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

## Self-hosting audit (21 Dec 2026, Jason's question)

GitHub reporting ~98.7% Rust is a byte count over recognised
languages: `.tc` is not a GitHub-known language and there is no
`.gitattributes`, so TangoCode source is largely invisible to that
figure. Local line count at v1.4.2: 18,661 lines `.tc` vs 18,723
lines Rust + 146 Kotlin — but that also flatters, because
`tools/frontend.tc` (1,852) and `tools/checker.tc` (4,097) are
parity copies whose logic is embedded again inside
`tools/runtime.tc` (9,960). The honest audit is by role:

| Piece | In TangoCode? | What still runs in Rust/other |
|---|---|---|
| Lexer + parser | **Yes, running** — inside `tools/runtime.tc`, parses every user program; `tools/frontend.tc` is the parity copy | Rust `tango-syntax` (3,699 lines) parses/checks the embedded `runtime.tc` itself (bootstrap) and owns the diagnostic catalogue |
| Checker | **Yes, running** — inside `runtime.tc`; `tools/checker.tc` parity copy | Rust `tango-semantics` (3,052) checks `runtime.tc` at bootstrap |
| Interpreter/runtime | **Yes, running** — `runtime.tc` executes user programs, no Rust fallback | Rust `tango-runtime` (7,478 + driver 1,975 + memory 470) is the bootstrap interpreter that executes `runtime.tc`, plus host protocol, sandbox/consent, timers/threads, session watchdog |
| Compiler / bytecode / native | **No — does not exist yet** | `tango build for …` (Rust CLI) only shells out to `cargo build` for the host; user programs are interpreted, never compiled |
| CLI | **Partly** — `tools/cli.tc` (177) owns usage/menu/help/explain wording + did-you-mean; `format.tc` (66) and `test.tc` (18) own format/test wording | Rust `tango-cli` main (604) owns dispatch, argument parsing, file/process/terminal edges, watch, benchmark timing, build, consent prompt |
| Tests | **No** — no TangoCode test framework or `*_test.tc` files; `.tc` examples/apps/stdlib are executed *by* Rust tests | All 185 core tests at v1.6.0 are Rust `#[test]` in the crates (+ shell tests); parity corpora live in Rust test tables |
| Stdlib / apps / examples | **Yes** — stdlib (text/collections/maths/screen/game/physics/json/dates/random), calculator/Breakout/notes/scale, examples | Host builtins they call (maths, files, timers) are Rust bootstrap functions |
| GUI | **Seed only** — `stdlib/screen.tc` (38) + `game.tc` (18) generate escaped HTML/canvas draw commands from TangoCode | Rust shell (831) validates/renders the page and embeds the JS bridge; Kotlin host (146) owns Android WebView/JNI; desktop wry+tao. No general widget/layout/event GUI toolkit yet |

So: execution switched over (Phase 4), self-hosting is **not**
complete. The Rust that remains is bootstrap + host + tests, and
the compiler, TangoCode test suite, full CLI and GUI are open
work — Phase 6 and Phase 7 below. Rust never reaches literal
zero (ADR 0013): something must run the first copy, and the
sandbox/JNI/signing boundary stays host-side. The goal is that
everything *above* that thin host is TangoCode.

### Where TangoCode expands (expansion points)

1. **Language**: new words/types only via ADR + plain-words test;
   spec `docs/spec/language.md` is the frozen contract each
   addition amends.
2. **Stdlib modules**: new `stdlib/*.tc` modules (embedded,
   example-tested) — the cheapest expansion; no host change
   unless a new builtin is needed.
3. **Builtins/host capabilities**: new host functions only with a
   security design (capability, consent, sandbox — ADR 0016/0026
   pattern), never raw FFI/network by default.
4. **Tools**: new `tools/*.tc` programs run embedded by the thin
   host (format/test/cli pattern) — formatter, linter, doc
   generator, package tool.
5. **Apps/GUI/games**: `apps/` proofs and the Phase 7 GUI words;
   draw/widget commands validated host-side, logic in TangoCode.
6. **Compiler back ends**: bytecode first (Phase 6), native only
   if measured; each back end parity-tested against the
   interpreter.
7. **Packages**: only when real code demands (Phase 3 scale proof
   did not); local-first, security design before any fetching.

## Phase 5 — 2D games, widened (in progress; was Phase 4)

Status 22 Dec 2026 evening: v1.6.2 tagged Latest 0c9dc5f (CI #615, Jason Termux+APK multi-touch verified; 1.6.1 A1-A4 verified untagged). 1.7.0 shell save store + particles built/pushing, Jason APK persistence test owed. Phone fps unverified. Roadmap expansion merged 22 Dec (Jason decisions below); full proposal: reference roadmap-expansion-proposal-2026-12-22.md.

Breakout proved the canvas boundary; this phase makes 2D a real
scope, not one proof. Game logic stays in TangoCode; the shell
keeps validating every draw/input command (no script injection),
and each slice that touches the shell gets Jason's APK check.

**Jason decisions 22 Dec 2026 21:35 (expansion merge):** Phase 9
connected/distribution approved as its own phase. Second genre is
a **word game**, preceded/accompanied by a **physics
super-enhancement slice** — physics fully tested and extremely
enhanced, not just proven. Playground only after sandboxing is
super-hardened against outside threats (see Phase 7). Major
versioning: stability promise is key — engine-complete/second
genre is the **2.0 gate**, connected is the **3.0 gate**, minor
increments until a stability promise changes. Simple CLA adopted 22 Dec 2026 (CLA.md + CONTRIBUTING.md,
Jason decision) — settled.

- [~] **Loop and timing**: fixed 16ms timestep landed in
  Emberfall slice 1 (elapsed-ms accumulator, stall clamp);
  measured phone frame budget, deterministic replay from
  recorded inputs + seeded random still owed.
- [~] **Input**: held buttons, keyboard, mouse/touch drag
  landed slice 1; multi-touch and gamepad where the host
  allows, and `when`-style input events, still owed.
- [~] **Drawing**: sprite groups/animation, clamped
  scrolling camera and tilemaps landed; zoom, layers,
  particles, text/fonts, more shapes still owed.
- [~] **World**: reusable scenes/entities/tilemap/collision/
  save words landed in `stdlib/game.tc` (1.6.0) with Emberfall
  rebuilt on them; simple rigid-body motion and shell save
  consent/root (APK save currently denied gracefully) owed.
- [~] **Sound**: tone sequences/effects with validated
  parameters landed (1.6.0, shell spaces notes); sampled
  audio waits for assets (Phase 8).
- [~] **Physics super-enhancement (Jason, 22 Dec)**: built
  locally 1.8.0 (not pushed/tagged, Jason Termux+APK proof
  owed): slopes, moving platforms, triggers, raycasts,
  rigid-body motion, friction/restitution, units checked
  like Angle/Duration (ADR 0037), sweep broad-phase,
  deterministic step + replay checksum, table/property
  tests, Emberfall slope + moving platform + trigger
  level. Springs already existed; joints wait for measured
  demand. VM frame budget measured (docs/benchmarks.md);
  phone fps unverified, Float64 multi-body is simulation
  grade on this interpreter, Int game words are the frame
  path for the word game (falling letters/tiles).
- [~] **Sprites/animation/camera/UI/audio/input/levels**:
  built locally 1.9.0 as opt-in `stdlib/engine.tc`
  (ADR 0038, not pushed/tagged, Jason Termux engine
  example proof owed; Emberfall untouched so frame/save
  behaviour cannot regress). Shell halves still owed:
  graded beep gain, gamepad/swipe/pinch host events,
  measured phone fps. Item as originally written:
  shape-sprite sheets, frame animation, flip, tint; camera
  shake/zoom/follow-smoothing/transitions; scene stack;
  menus/HUD/dialogs in-canvas; music tones, volume/mute
  persisted via save store; remappable input, swipe/pinch,
  gamepad-if-present (absent = failure value); tilemap level
  from text, spawns, checkpoints; entity-component-lite
  (records + plain functions, no macro ECS); pathfinding,
  procedural-generation kit, dialogue/quest checked data;
  game accessibility (remap, colour-blind palette checker,
  text scaling, reduced motion, sound-cue subtitles);
  performance overlay + measured phone fps; deterministic
  replay/input recording.
- [x] **Save-store layers** (1.11.0 local): settings/
  high-score tables, profiles, export/import code text,
  delete-my-data on the 1.7.0 store, visible in both
  games. No cloud/account.
- [~] **Proof games**: Emberfall side-scroller built and
  Jason-verified; second genre **word game** (Jason, 22 Dec)
  built only on reusable words, using enhanced physics,
  UI/save/input. Engine gaps fixed in `game.tc`, not the game.
  A game that only runs in tests does not count.

Exit gate (= **2.0 gate**, Jason 22 Dec): a new 2D game can be
written in TangoCode alone — loop, input, drawing, enhanced
physics, sound, save — word-game proof included, runs on the
phone at a measured, stated frame rate, stability promise
stated. Major version only when that promise changes.

## Phase 6 — complete self-hosting: compiler, tests, CLI (Jason, 21 Dec 2026)

1.15.0 stage note: testing framework words + CLI run-plan logic landed (ADR 0044); corpus port, tango test discovery, spine de-duplication and bytecode compiler remain open below — boxes stay unticked until their exit gates pass.

Closes the audit gaps above. Order inside the phase: test
framework first (it proves everything after it), then CLI, then
compiler — each parity-gated (ADR 0013), fixes first.

- [ ] **Tests in TangoCode**: a test framework in TangoCode
  (`stdlib/test.tc` words + `tango test` discovering and running
  `*_test.tc` files with plain pass/fail wording), assertion and
  table-case support, seeded property/fuzz cases expressible in
  TangoCode. Port the parity corpora (front end/checker/runtime
  tables) and example/stdlib expectations into `.tc` test files
  so the language tests itself. Rust tests shrink to what only
  Rust can prove: bootstrap, host protocol, sandbox/consent,
  shell/Kotlin/JNI boundary, coverage gate — a test suite cannot
  be the sole proof of the host it runs on, so that thin Rust
  layer stays and is named, not hidden.
- [ ] **CLI in TangoCode**: command logic moves from Rust main
  into `tools/cli.tc` (dispatch decisions, new/watch/fix/
  benchmark logic, plain-words audit) behind a narrow host
  protocol (args in, file/process/terminal requests out, same
  pattern as the runtime driver). Rust keeps only process start,
  filesystem, terminal, consent prompt and exit codes. Same CLI
  tests must pass; no `--` prefixes taught to beginners.
- [x] **De-duplicate the spine** (1.18.0 local, ADR 0047: one spine.part, generated tools, drift test; push/CI/device owed): `frontend.tc`/`checker.tc`
  parity copies and the copies embedded in `runtime.tc` become
  one source (module composition or generated embedding with a
  drift test), so a lexer/parser/checker fix lands once.
- [ ] **Compiler in TangoCode**: a bytecode compiler written in
  TangoCode (`tools/compiler.tc`: checked AST → bytecode) plus a
  bytecode format spec; the VM starts as thin host code and the
  compiler is parity-tested against the interpreter on the full
  corpus (same output, same diagnostics, caps/fuel preserved).
  Measured speed gate before switch-over: startup, loop, append,
  Breakout frame on Jason's phone vs the interpreter numbers.
  Native compilation/JIT only if bytecode numbers still demand
  it (own ADR). `tango build` then builds the *user program*
  (bytecode bundle + host), not just the host via cargo.
- [ ] **Bootstrap shrink, stated honestly**: after the above,
  restate exactly what Rust remains (bootstrap interpreter/VM,
  host edges, sandbox, shell/JNI, thin host tests) with line
  counts, and add `.gitattributes` so GitHub language stats stop
  hiding `.tc` (linguist mapping is presentation, not proof).

- [ ] **Tooling/stdlib depth riding Phase 6**: syntax
  highlighting packs generated from spec; profiler (time/fuel
  by function/line, plain words); error fix suggestions +
  `tango fix` diffs; stdlib completion — nested JSON, dates/
  timezones, Unicode grapheme text, collections depth
  (sets/queues/sort/group), CSV/plain config, host crypto
  (hash/secure random, capability-gated); ranges/slicing,
  text formatting words, structured-concurrency hardening
  (task groups, timeouts/cancellation as values); startup/
  incremental-check caching; coverage-guided fuzzing in CI.

Exit gate: `tango test` runs a TangoCode test suite that covers
the language corpus; CLI logic is TangoCode behind the host
protocol; user programs can be compiled to bytecode by a
TangoCode compiler at measured speed; remaining Rust is listed
by role and line count. CI green + Jason device-verified.

## Phase 7 — GUI in TangoCode + developer experience (Jason, 21 Dec 2026)

1.15.0 stage note: gui.tc widgets/layout/events + sandbox path words landed (ADR 0044); GUI proof app, LSP/debugger/formatter and playground hardening remain open below.

- [ ] **GUI words in TangoCode** (`stdlib/gui.tc`, growing out of
  `screen.tc`): windows/pages, layout (rows/columns/stack),
  widgets (heading, text, button, text input, list, toggle,
  slider), events in the `when`/tap style as plain values — no
  raw host objects, no script injection: the program emits
  validated widget commands, the host renders them (WebView
  shell first, same narrow boundary as ADR 0018/0020) and sends
  taps/inputs back. Escaping rules from `screen.tc` carry over;
  accessibility basics (labels, focus order, text scaling) are
  part of the words, not an afterthought.
- [ ] **GUI proof app**: a real multi-screen app written only in
  TangoCode GUI words (e.g. notes with list/edit/save through
  `allow files`), on Android + desktop shell, Jason device-
  verified; calculator/Breakout re-expressed on GUI words only
  if it does not regress them (Breakout stays canvas/game words).
- [ ] **LSP** on the TangoCode front end + checker (diagnostics,
  hover types, go-to-definition) once both are parity-proven —
  building it earlier means building it twice.
- [ ] **Debugger**: breakpoints/step/inspect over the interpreter
  (and bytecode VM if Phase 6 landed it); design against the
  fuel/depth machinery already present.
- [ ] **Proper formatter**: indentation-aware, beyond 0.111.0
  blank-line collapsing; round-trip property tests reuse the
  ADR 0029 harness.
- [ ] **Guide refresh**: guide v0.4 from the frozen spec + whatever
  Phases 1–6 changed; examples all CI-run as now.
- [ ] **Sandbox super-hardening before playground (Jason,
  22 Dec)**: threat model for untrusted code from outside —
  resource exhaustion, sandbox escape, host-boundary injection,
  consent forgery, supply-chain; fuzz/property/mutation gates,
  precise Do-Not-Claim wording. No playground until this passes
  its own audit; playground then runs real runtime, zero
  install, no account, gallery examples CI-executed.
- [ ] **DX depth**: linter with formatter, doc generator with
  doctest rule (docs examples CI-run), project templates,
  REPL depth (multi-line, history, `:help <word>`), error
  wording snapshot corpus, `explain` worked examples,
  accessibility/contrast checker in screen/game words.

Exit gate: a GUI app can be written in TangoCode alone and runs
on phone + desktop; LSP/debugger/formatter work on the
TangoCode spine. CI green + Jason device-verified (shell touched).

## Phase 8 — assets, performance and v2 candidates (later; was Phase 6/7)

1.15.0 stage note: assets.tc manifest/hash/version/licence validation landed (ADR 0044); asset loading/packaging/hot-reload remain open below. 3D stage also landed in 1.15.0: physics3d.tc + Orbitfall third APK.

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

- [ ] **Bytecode VM tuning** only if frame/benchmark numbers
  demand it after the Phase 6 bytecode compiler lands (bytecode
  itself is Phase 6 only, not Phase 8; measure before claiming
  60fps headroom).
- [ ] **3D** only after the Phase 5 2D scope is genuinely good
  and measured; its own ADR and proof gate.
- [ ] **User generics / overloads / dynamic objects (`?.`)**: parked
  since before 1.0; each needs its own ADR and real-code demand,
  not symmetry for its own sake.
- [ ] **Native compilation/JIT, hot reload, AI-native compilation**:
  explicitly parked; revisit only with evidence.
- [ ] **Distribution**: one-command signed install
  Windows/Linux/Android (Termux first-class), checksums,
  provenance/SBOM, opt-in signed update channel with rollback,
  reproducible bundles, app-store privacy label generated from
  declared capabilities.
- [ ] **Packages (local-first)**: folder+manifest (name, version,
  capabilities, licence), offline zip/folder first, lockfile +
  vendoring, breaking-change checker, capability declarations
  in contracts checked by checker. No install scripts, ever.
  Registry itself is Phase 9.
- [ ] **i18n/accessibility**: message catalogues, plural rules,
  locale number/date formats, RTL GUI layout; diagnostic/guide
  translations later, error codes stable, keywords never
  localised. Unicode identifiers own ADR with homoglyph analysis.


## Phase 9 — connected / distribution (Jason approved 22 Dec 2026)

**3.0 gate**: connected capability changes the stability/security
promise, so it is a major version, minors until then. Security
ADR before any code in this phase; no silent network, telemetry,
or accounts-by-default, ever.

- [ ] **HTTP client**: capability + consent + per-program domain
  allow-list, bounded responses, `Result` failures, no silent
  redirect to new domains.
- [ ] **Embedded database**: file-backed, plain-words queries
  over records, versioned migrations, no string-built queries
  (injection-proof by construction).
- [ ] **Registry + showcase**: signed, versioned,
  capability-labelled packages; publish/install round-trip;
  install shows exactly what a package may touch; no install
  scripts. CLA adopted 22 Dec 2026 (CLA.md); outside
  contributions merge only with CLA sign-off in the PR.
- [ ] **Multiplayer/host capabilities**: deterministic lockstep
  (replay-based) before client-server; camera/sensors/
  notifications/share as validated consent words, own ADR each.
  Interop is capability words, never raw FFI/`unsafe`.
- [ ] **Community/money**: contributing guide (landed with CLA 22 Dec 2026) + code of
  conduct; showcase/gallery; MIT core, money around
  language (paid tooling/hosting/support/dual licensing later),
  beginner features never paywalled; trademark when uptake
  makes it matter.

Exit gate (= **3.0 gate**): connected programs run only with
declared capabilities + consent, registry round-trip proven,
stability promise restated. CI green + Jason device-verified.

## Pain points of other languages — TangoCode answer (22 Dec merge)

Full table in proposal §3. Standing answers, existing vs
proposed marked there: Python dynamic/`None`/packaging →
checked inference, `Option`, one install+lockfile; JS/TS
coercion/npm scripts/config maze → strict equality, no install
scripts, one `tango` tool, sandboxed playground; Rust cliff/
`unsafe` → copy-on-write + heap budget, no user `unsafe`, plain
errors; Java/C# verbosity/null → `show` is a program, `Result`
values, namespaces; Go error repetition/nil → `try`+exhaustive
`match`; Lua tables/globals/fragmentation → distinct checked
types, scoped, versioned spec; Scratch cliff → no dialect,
block view only as round-trip view of same source; GDScript
engine coupling/string paths → general-purpose, checked values;
Dart/Flutter nesting/channels → shallow layout values,
capability words; Kotlin/Swift toolchain/platform gravity →
`tango build`, cross-platform ADR, no force-unwrap; PHP loose
comparisons/injection → strict, injection-proof boundaries;
Ruby magic/style wars → no metaprogramming, one obvious way,
formatter-enforced. Cross-cutting: cryptic errors, dependency
hell, works-on-my-machine, security-afterthought, silent perf
cliffs, lying docs, version churn, tooling maze, beginner
cliff, bolted-on accessibility — each has a named roadmap item
above; none is claimed solved until its proof gate passes.

## Do-not-build list (22 Dec merge)

Beginner dialect/simple mode; block editor as separate language;
raw FFI/`unsafe`; silent network/telemetry/accounts-by-default;
package install scripts; metaprogramming/macros hiding behaviour;
implicit conversions/truthiness/null; multiple ways to do same
thing (comment exception ADR 0027 stands, no third spelling);
localised keywords; cloud saves/accounts in save store; hot
reload in release builds; 3D before 2D genuinely good+measured;
native/JIT on speculation; user generics/overloads/dynamic
objects on symmetry; paywalled beginner features; AI-required
anything; framework-style mega-stdlib modules.

## Deep dive 25 Dec 2026 — everything mapped, nothing dropped

Jason ordered (25 Dec evening): insert everything in the
comprehensive deep dive
(`tangocode-reference/reviews/2026-12-25-comprehensive-deep-dive.md`)
into this roadmap, and fix popup/save-restart/update-over/load
now (1.13.0, ADR 0042). Verdict carried forward: language core +
self-hosted runtime + 2D games real and device-proven in parts;
deviations below are roadmap work, not footnotes.

### Deviations vs asks, and where each lands

| Deviation (deep dive) | Lands | Proof gate |
|---|---|---|
| Save consent restart crashes on device, local non-reproduction, repeated hypothesis slices | Phase 5 fix-first: 1.13.0 live file gate, no restart; breadcrumb evidence if recurs, no more hypothesis slices without it | Jason APK Allow/No/Delete both games, persistence force-close/reopen |
| Speed/startup traded for meta-circular purity; fps/load weak | Phase 5 frame budget + Phase 6 bytecode/cache + Phase 8 performance; startup budget in benchmarks | Measured frame/startup numbers each slice; phone FPS line; load time Jason-reported |
| Records/Memory Room lag, stale headers | Standing: headers+tails audit every slice, CURRENT-STATE/reference/protocol/README/CHANGELOG/roadmap/guide/spec/errors/benchmarks/ADR index | Grep-verify + read-back before reporting; owed named honestly |
| Invisible engine slice 1.9 violated visible rule | Standing rule (Jason 23 Dec): visible/testable in game/APK or say why not, named slice that shows it | Jason can see/test each slice |
| Update-over broken despite consistent-signing claims; CI printed cert, never asserted | 1.13.0 CI asserts fingerprint + package + versionCode monotonic, no-secrets fails loud; 1.13.0 expected fingerprint was transcribed wrongly (both 64 hex), 1.13.1 corrects it and adds exactly-64-lowercase-hex guard | CI green with asserted cert; Jason update-over install both APKs |
| Popup remains into next game (reset never cleared panel) | 1.13.0 fix + permanent test both games | Game Over -> Start, panel gone, Jason device |
| Load screen long since beginning (runtime.tc parse/check every launch/restart) | 1.13.0 prewarm + OnceLock cache + no consent restart; Phase 6 snapshot/bytecode/lazy stdlib; progress on loading page | Startup probe numbers; Jason load report |
| Beginner friction: install/load/save, no playground/templates/guide v0.4, CLI dispatch Rust | Phase 6 CLI logic; Phase 7 DX (below) | Newcomer path timed: install -> first program -> game |
| engine.tc largely unused by games; local menu/HUD duplication | Phase 5: games consume engine or engine shrinks to what games use; reusable-first audit | Both games on shared words, no duplicated panel/menu logic |
| Coverage shell/.tc/Kotlin ungated, no branch | Coverage programme: shell/Kotlin/JNI + .tc stdlib/tools/examples gates, branch when toolchain allows | CI gate numbers restated, floors never lowered |
| Bundle-mode `allow files` recheck gap | 1.13.0: bundle bit = declaration only, host gate authoritative per operation; undeclared denied | Driver live-gate test incl. undeclared row |
| Signing assertion gap, release signing untested | 1.13.0 assert; Phase 8 release route own slice + device proof | Asserted cert in CI; release APK device-verified before claim |
| Save persistence / phone fps / keystore backup / Memory Room counts unverified | Standing opens; Jason device + backup confirmation | Named unverified until evidence; never claimed |
| No compiler/bytecode, tests/CLI/GUI not in TangoCode, Rust not minimal | Phase 6 self-hosting, Phase 7 GUI; honest claim gate | Parity tests; Do-Not-Claim list below |

### Newcomer friendliness (deep dive query)

Phase 7 DX, in order, each visible: error fix-suggestions
(plain-words, one-tap apply where safe), proper formatter +
linter, REPL depth, project templates (calculator/game/app),
doctests in guide, guide v0.4 with runnable examples,
playground ONLY after sandbox super-hardening vs outside
threats (Jason 22 Dec), LSP + debugger on parity-proven front
end/checker, local-first package manager with capability
declarations. Stdlib completion feeding friendliness: nested
JSON, CSV/config, timezones, Unicode graphemes, collections,
ranges/formatting, structured concurrency, host crypto.
Fuzz/property in CI standing. Proof gate: a newcomer script
(install, hello, calculator change, game tweak) timed and
error-checked; beginner-friendliness decided Jason+Muse only.

### 3D games needs (deep dive query)

Not ready; prerequisites in order: (1) Phase 6 bytecode/draw
batching measured — interpreter frame cost gates everything;
(2) Phase 8 asset manifest (mesh/material/texture, hashing,
licence); (3) GPU host capability: validated command buffer
like `draw:` to WebGL/Vulkan via shell, program text cannot
inject shaders unchecked; (4) stdlib Vec3/Mat4/quaternion,
scene graph, camera, lighting + plain-words shader subset;
(5) 3D physics (extend ADR 0037 units/materials), pointer
lock/touch orbit input, spatial audio. Proof gate: spinning
cube visible slice in its own APK, measured fps, before any
3D engine claims. 2D genuinely good first (ADR 0003 gate).

### Memory Room in TangoCode needs (deep dive query)

Not buildable today; proof app defined: 100-node graph,
drag/search/save/reopen. Needs: Phase 7 GUI toolkit
(widgets/layout/text input/scroll), canvas graph with
pan/zoom/drag nodes + hit-testing + force layout, pinch
gestures, accessibility, undo; persistent storage beyond
save store (embedded DB or JSON files + migrations, search/
index, import/export — save store 1MiB/slots too small);
Phase 9 sync later. Current screen/game words insufficient:
no text-input widgets, no drag-node state, no DB. Proof
gate: Memory Room proof app in own APK, Jason drags/searches/
saves/reopens 100 nodes.

### Action register (deep dive A1-A10)

A1 popup reset+test — 1.13.0. A2 consent no-restart +
breadcrumb evidence — 1.13.0. A3 signing fingerprint/package/
version assert CI — 1.13.0. A4 startup cache+budget —
1.13.0 prewarm/budget, Phase 6 snapshot/bytecode. A5 records/
Memory Room recount — parent, standing. A6 keystore backup —
Jason, standing. A7 tag decision after device pass — Jason.
A8 Phase 6 tests/CLI/dedupe/bytecode. A9 GUI toolkit proof
(Phase 7, Memory Room proof app). A10 assets manifest
(Phase 8). Nothing dropped: every deep-dive finding is a row
above or an existing phase item.

### Do Not Claim (deep dive, standing)

Save works, update-over works, 60fps, compiler exists,
tests/CLI/GUI in TangoCode, Rust minimal/start-only, records
current, keystore backed up, 3D ready, Memory Room buildable
today — until each has its proof gate evidence above.


## Open-items register (everything open, and where it lands)

Nothing open lives only in chat or memory; each item has a phase
or a named trigger. New opens get a row here the day they appear.

| Open item | Lands |
|---|---|
| Checker/runtime execution switched (Phase 4, v1.4.2); Rust bootstrap/host/tests remain | Phase 6 shrink + restate |
| ~~Front-end depth 63 vs Rust 127; self-parse speed~~ | Closed Phase 1, v1.1.0 tagged |
| ~~Async tests use real waits~~ (deterministic scheduler landed; timing flakes at 0.111/1.2 cause still unverified) | Closed Phase 1, v1.1.0 tagged; flake cause standing |
| ~~Total-heap budget; memory collector decision~~ (ADR 0032, TC108; aggregate-heap trigger bypass is A4 in 1.6.1) | Closed Phase 2, v1.2.0 tagged |
| ~~Breadcrumb keep/remove~~ — keep permanently (Jason 24 Dec) | Settled |
| Shell local compile (no GTK); Kotlin host device-only proof | Coverage programme |
| ~~No JSON/dates/random~~ (landed 1.3.0, json flat); no network or FFI | Closed Phase 3, v1.3.0 tagged; network/FFI only with security design + real demand |
| ~~Packages/registry~~ (scale proof did not demand; ADR 0033) | Closed Phase 3 — revisit only on real demand |
| ~~Private-function inference deferred (ADR 0024)~~ (re-deferred in writing, ADR 0033) | Closed Phase 3 — revisit on real-code demand |
| ~~First-error-only diagnostics~~ (kept as the rule, ADR 0033; module attribution + explain hint landed) | Closed Phase 3 |
| No LSP/debugger; formatter blank-lines only | Phase 7 |
| No compiler/bytecode; user programs interpreted only | Phase 6 |
| Tests all Rust; no TangoCode test framework | Phase 6 |
| CLI logic Rust main; cli.tc wording only | Phase 6 |
| frontend/checker parity copies duplicated in runtime.tc | Phase 6 |
| No general GUI; screen/game words seed only | Phase 7 |
| GitHub language stats hide .tc (no .gitattributes) | Phase 6 bootstrap restatement |
| Native/JIT/hot reload/AI-native compilation | Phase 8, measured demand only (bytecode compiler itself is Phase 6) |
| User generics/overloads/dynamic objects (`?.`) | Phase 8, own ADR + real-code demand |
| Keystore/password backup unconfirmed (Jason; never in chat) | Standing — losing it ends update-over installs |
| ~~CLA parked (Jason, 13 Dec)~~ — simple CLA adopted 22 Dec 2026 (CLA.md/CONTRIBUTING.md); MIT now, money later | Settled — PR sign-off required before merge |
| Tag cleanup / milestones-only from 1.0 undecided | Standing — delete nothing without Jason's say-so |
| CI #365 `BadPaddingException` cause unverified | Standing — signing works; do not claim the `GITHUB_ENV` export as proven fix |
| Memory Room counts lag (owed parent many slices); phone overlap fixed, Jason verified 24 Dec | Standing — recount owed parent |
| Second genre word game + physics super-enhancement (Jason 22 Dec) | Phase 5, 2.0 gate |
| Playground sandbox super-hardening vs outside threats (Jason 22 Dec) | Phase 7, before playground |
| Phase 9 connected/distribution; 3.0 gate (Jason 22 Dec) | Phase 9 |
| ~~CLA explanation/decision pending~~ — explained and adopted 22 Dec 2026 | Settled |

## What "done" means per phase

Same as 1.0: Must items checked against evidence, CI green on the
final head, Jason device-verified where the slice touches the
device, coverage numbers restated and not regressed,
CURRENT-STATE/reference/protocol/Memory Room updated and read back
before reporting — not claimed from intention.


1.10.1 (24 Dec 2026, Jason): Wordfall switch crashed on device; one game per APK build, no switch — CI builds Emberfall and Wordfall APK artifacts separately, distinct labels/packages/save folders.

1.10.2 (24 Dec 2026, Jason: letters drop too fast): sub-pixel fall, first word ~4.1s to fall (was ~0.9s), cap rises per completed word to ~2.45s, HUD Speed 1-6 visible. 1.10.1 verified: Jason second pull reached a3b5736, tango 1.10.1, wordfall-ok (earlier pull predated push landing in his clone view; discrepancy resolved).

1.11.0 (24 Dec 2026, local, not pushed/tagged): Wordfall miss crash fixed (tail if/else gave Unit; Decimal lives bar froze canvas), save-store layers visible in both games (sound, top-5, profile name, export/import code, delete-my-data), frame cost Wordfall 76-132 -> 22-26ms and Emberfall 388-436 -> 74-95ms per frame:33 on the build VM, FPS line in both APKs. Jason: breadcrumbs keep permanently; Memory Room phone overlap fixed and verified by Jason. 1.10.2 CI #683 head 2a82d00 Jason verified works/speed better.

1.12.0 (24 Dec 2026, local, not pushed/tagged): Jason 1.11.1 screenshots/report — Wordfall loading page said Emberfall, letter speed good, repeated taps one direction slowed input, full correct word caused slowing, Game Over works (score 69, saves off), Emberfall save still crashes, FPS to improve way further. Fixes: loading/error label per game from CI tangoLabel via BuildConfig; input coalesced/bounded in page JS and Kotlin (duplicate down/up dropped, opposite cancels, cap 8, protected start/pause/consent/delete, frames rotate not starve, movement taps no breadcrumb sync I/O); save checksum single-parse/host split (same checksum values, old saves verify), word-complete saves only when best changed, huge-best import overflow fixed, restart failure falls back to playable file-denied session, staged save/consent breadcrumbs (kind only). Frame frame:33 VM Wordfall 21.3/25.4/27.9 -> 16.9/19.3/20.0ms, Emberfall 96.4/91.0/74.6 -> 62.3/50.0/47.6ms; word-complete ~161-163ms, Emberfall won frame 207-247ms (baseline contended, ratios evidence). Emberfall save crash not reproduced locally; hypothesis seconds-scale save freeze/watchdog or consent-restart peak, device root cause unverified — breadcrumb/status is evidence if recurs. ADR 0041.

1.13.0 (25 Dec 2026, local, not pushed/tagged): deep-dive fixes — popup clears on new game both games, consent/delete live file gate no session restart, CI asserts signing fingerprint/package/versionCode and fails with no secrets, runtime prewarm/load cache + startup budget, deep dive inserted into roadmap (deviations/newcomer/3D/Memory Room/action register mapped, nothing dropped). ADR 0042. Jason device test owed after push/CI; v1.7.1 remains tagged Latest.

1.13.1 (25 Dec 2026, local, not pushed/tagged): signing-assert fingerprint transcription fix only. 1.13.0 expected 8c9814f2550f2bfe0ccb7f6de37dfeae0a0d8ce5b6a7e83ce1c1e3b8eb8afb50 was wrong after the 8c9814f2 prefix (browser-report transcription); actual consistent cert is 8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c. Both are 64 hex chars, so CI now asserts exactly 64 lowercase hex chars for expected and actual (naming lengths) before comparing, and versionCode floor rises to above 11300 (11301). No language/game change; 1.13.0 deep-dive fixes ride along unverified on device. Jason APK update-over test still owed after push/CI; v1.7.1 remains tagged Latest.

- 1.14.0 (30 Dec 2026, local, not pushed/tagged): Jason 1.13.1 — Wordfall will not update over, Emberfall ok; Wordfall start 11s, Emberfall 13s; both saves allowed/not banner visible, no save crash reported (recorded verified as reported; popup/persistence not separately confirmed). Update-over standardised in docs/update-over.md (package per game, one cert fingerprint, versionCode major*10000+minor*100+patch strictly rising, CI asserts all three, one-time uninstall if installed cert differs, export code first). Startup snapshot ADR 0043: checked AST snapshots shipped for both games, shell starts from snapshot skipping lex/parse/check; VM session start Wordfall 8.486s -> 1.583s, Emberfall 9.085s -> 1.955s; Kotlin nativeStart before WebView setup. Snapshot equality + malformed-table tests permanent. Phone start/update-over unverified; v1.7.1 remains tagged Latest.

- 1.15.0 (30 Dec 2026, local, not pushed/tagged, ADR 0044): Jason blast-roadmap chunk, all stages: (1) physics joints/springs, continuous swept collision, sleeping bodies, islands in stdlib/physics.tc; (2) Phase 6 stdlib/testing.tc check/expect/report + examples/testing.tc, CLI run/check argument logic in tools/cli.tc run-plan (host carries out plan, malformed = usage), dedupe/bytecode measured note only (frontend 1852 + checker 4112 parity lines beside runtime.tc 10434; no fake compiler); (3) Phase 7 stdlib/gui.tc widgets/layout/events validated + examples/gui.tc, sandbox safe_path/safe_asset_name words, no network; (4) Phase 8 stdlib/assets.tc manifest/hash/version/licence validation + examples/assets.tc (hash is a checksum, not security); (5) 3D stdlib/physics3d.tc Vec3/Mat4, sphere gravity/plane/sphere collision, perspective projection + examples/physics3d.tc, third app Orbitfall (apps/orbitfall/screen.tc, falling/bouncing projected spheres) own shell feature orbitfall + CI third APK tangocode-orbitfall-apk package uk.tangocode.shell.orbitfall label Orbitfall signing assert/versionCode 11500 floor above 11400, startup snapshot shipped (VM start 3.531s source -> 0.821s snapshot; Emberfall/Wordfall snapshots byte-identical). One game per APK, update-over standard unchanged, breadcrumbs keep. Push/CI + Jason device test owed; Memory Room 1.15.0 node owed parent-side (artifact actions unavailable worker); v1.7.1 remains tagged Latest.

- 1.15.1 (31 Dec 2026, local, not pushed/tagged): Windows CI snapshot line-ending fix. A CRLF checkout of a shipped LF snapshot broke header lines and length prefixes: Orbitfall snapshot drift comparison failed and the shell one_game program did not start. Fix: normalize_snapshot_line_endings folds CRLF to LF in Session::start_snapshot, snapshot_source output, regenerate and the bundled drift comparison (lone CR payload data preserved); .gitattributes pins *.snapshot text eol=lf; snapshots regenerated byte-identical LF; permanent snapshot_crlf_checkout_starts_and_compares test (CRLF start/tap/reset, malformed CRLF TC109). versionCode 11501, CI floor above 11500. Push/Windows CI + Jason numbered checks owed; v1.7.1 remains tagged Latest.

- Jason 1.15.1 device results (31 Dec 2026, head 81a9c57, CI #763 green, three APKs): 1 Termux 1.15.1 all ok (testing FAIL line intentional example, 10 of 10 then broken 1 of 2). 2 Emberfall install-over ok, 3s start, Start/move/jump good, saves slow but works, No saves works, saves should be automatic in background, Game Over panel disappears on new game, FPS good idle, slight drop moving platform/enemy. 3 Wordfall install-over no (error), uninstall + fresh install, saves ok once game over otherwise panel remains until new game, 3s start, FPS could be a tad better, controls/catch ok. 4 Orbitfall all works, 3s start, bounces forward/back, boundaries need adjusting, FPS ok could much improve. Not tagged; v1.7.1 Latest. Save persistence across force-close/reopen not separately confirmed; phone fps numbers not reported.

- 1.16.0 (31 Dec 2026, local, not pushed/tagged, ADR 0045): Jason 1.15.1 numbered results — Termux all ok (testing FAIL intentional); Emberfall install-over ok 3s, saves slow works, should be automatic background, panel disappears, FPS good idle slight drop platform/enemy; Wordfall install-over error, uninstall+fresh done, panel remained until new game unless game over, 3s, FPS tad better; Orbitfall works 3s, boundaries adjust, FPS ok could much improve. Fixes: automatic background saves all three games after consent (debounced pending flush pause/terminal/240 ticks, panel only Scores/Export, clears immediately Start/import/consent/delete); Orbitfall radius-aware depth walls/ceiling/caps/border + full save layers; FPS timer 33->16ms, no thread per tap, in-place draw script, shared Arc text, Orbitfall flat frame path. Frame:33 VM Wordfall 17.85/19.95/22.50 -> 16.88/19.34/20.03, Emberfall 63.60/50.61/48.38 -> 61.97/47.57/46.92, Orbitfall 170.55/165.79/165.80 -> 66.45/68.20/66.75 ms/frame. Phase 6 bytecode.tc measured subset + corpus.tc 48 cases; Phase 7 gui tree/focus/keyboard; Phase 8 assets FNV-1a64 + load pipeline; 3D boxes/camera; Phase 9 connected.tc sandbox-gated plans, no network execution. Example checks +142. versionCode 11600. Push/CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.16.1 (31 Dec 2026, local, not pushed/tagged): CI #777 head 581fb66 Windows shell 6 save tests failed (parent report). Root cause reproduced locally: Orbitfall shine = drawn / 4 is Decimal, draw line carried circle 108.5 206.5 5.5, shell int validator rejected whole draw (draw ignored) in every Orbitfall save/panel test; fixed whole-pixel Int((drawn - drawn % 4) / 4), snapshot regenerated. Hardening batch: AST atom() escapes backslash/CR (runtime+checker) so CRLF/backslash literals survive snapshot CRLF folding (game.tc save replace CRLF literal exposed length-prefix corruption, TC109); .gitattributes *.tc eol=lf; save_ok/save_value/from_saved normalize CRLF; consent/delete/driver file writes retry Windows sharing violation (raw OS 32)/PermissionDenied; save_test_root unique per call; shell CI tests run --release (device-matching profile). versionCode 11601, CI floor above 11600. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.17.0 (1 Jan 2027, local, not pushed/tagged, ADR 0046): Jason 1.16.1 — Termux all exact; Emberfall install-over 2s FPS better, stress test requested; saves all passed; Wordfall install-over 2/3s catch/miss/game over, slight FPS drop on catch, saves passed; Orbitfall install-over 3s FPS good, balls out through top line, saves passed; no other issues. Fixes: depth-aware Orbitfall ceiling (py <= 1+222*z/220), shell mash asserts whole circles in arena; visible Stress test button all games (Emberfall 60 sparks+12 goblins, Wordfall 48 letters, Orbitfall 24 spheres); Wordfall flat 64-slot particle ring, no record/append on catch frame. Phase 6: bytecode compile_block/run_block (define/change/assign, if/else, while, final value), examples 25->37 checks; dedupe stale frontend/checker headers corrected, triple-copy dedupe still open. versionCode 11700, CI floor above 11601. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.0 (1 Jan 2027, local, not pushed/tagged, ADR 0047): Jason dedupe decisions — one source generated; rid other languages but minimal Rust host remains; bytecode after dedupe; internal tools may break, beginner language unchanged; everything in TangoCode above thin host. Single spine source tools/spine/spine.part (lexer/parser/checker extracted unchanged from running runtime copy); tools/frontend.tc, tools/checker.tc, tools/runtime.tc generated by tools/generate.tc (TangoCode) from header+spine+tool parts; frontend canonical output preserved via renderer over spine AST; drift test reconstructs generated files from parts and asserts one lexer/checker per tool. versionCode 11800, CI floor above 11700. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.1 (1 Jan 2027, local, not pushed/tagged): CI #805 loop-limit parity fix. Root cause: ADR 0047 scaled every bootstrap execution to driver caps (loop 100M), so parity reference accepted loops user runtime stops at 1M. Fix: run_source_bootstrap restored to user contract caps (1M loop/256 depth/50M fuel); generated spine frontend/checker tools use explicit scaled entry point; permanent bootstrap_caps_are_user_contract_spine_caps_scaled (loop 1000001 + depth 300 both sides). versionCode 11801, CI floor above 11800. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.2 (1 Jan 2027, local, not pushed/tagged): Windows spine drift CRLF fix. Generated .tc LF-pinned but tools/spine/*.part were not, so Windows CRLF checkout made drift comparison fail on line endings alone. Fix: normalize CRLF to LF both sides in spine_generated_tools_match_parts (lone CR preserved, content drift still fails), .gitattributes tools/spine/*.part text eol=lf, permanent spine_drift_comparison_normalizes_crlf (CRLF equal, content unequal, lone CR). versionCode 11802, CI floor above 11801. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.19.0 (2 Jan 2027, local, not pushed/tagged, ADR 0048): Jason 1.18.2 head 6d4e054 CI #821 green, Termux exact, Emberfall works FPS laggy, Wordfall install-over movement/drop slight FPS drop, Orbitfall stress ok screenshot yellow sphere half above top arena, saves work, startup similar. Fixes: Orbitfall depth-aware physics + draw-time whole-circle clamp inside 8/352/74/406, shell mash asserts tightened; FPS frame dispatch/cache/locals/dirty HUD/scalar zones/burst slots/unrolled Orbitfall, VM frame:33 ratios Emberfall 1.41/1.40/stress3.83x, Wordfall 8.67/8.72/3.22x, Orbitfall 1.41/1.44/2.54x (stress motion tick-driven, phone FPS unverified). Bytecode fuller language subset 98 checks (functions/closures/collections/records/Result/Option/match/try/for/builtins; modules/IO/Angle/Duration/tasks gaps, no type checking, import check 44.6s VM, not production compiler). versionCode 11900, CI floor above 11802. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.19.1 (2 Jan 2027, local, not pushed/tagged): Windows shell identical_frame_is_ack_only_with_fps flake fix. Live-session test asserted on wall-clock FPS value and a title frame repeating exactly under CI load; replaced with deterministic frame_draw_script seam + fixed frame_ms table (0/0.4/16/33/100/1000ms, exact fps text, identical ack-only, changed redraws). No live behaviour change. versionCode 11901, CI floor above 11900. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
