# ADR 0003: Vision — simple to mammoth, one language

Date: 14 December 2026
Status: accepted. Jason's direction, stated 14 December 2026:
he is happy with the decisions and recommendations so far, and
wants it borne in mind going forward that he wants to create
great things with this language — "the very simple, to the very
advanced. Simple calculator up to game design. Mammoth
applications. Whilst maintaining security, speed and beginner
friendliness."

## What this means

1. **One language, no beginner dialect.** The `show(...)` a
   beginner writes on day one is the same language that builds
   a game or a mammoth application. Nothing learned early is
   thrown away, and there is no "real mode" switch. Complexity
   is progressively disclosed: you meet a feature when your
   program needs it, not before.
2. **Layers, not walls.**
   - Layer 0, first program: `show`, `define`/`change`,
     arithmetic, Text. Minutes to first success.
   - Layer 1, real programs: functions, types, modules,
     Result/match, collections.
   - Layer 2, applications: async tasks, `when` events, UI
     host, files/network through capabilities.
   - Layer 3, advanced: concurrency, performance controls,
     native compilation, capability-gated FFI/interop,
     packaging and distribution.
   Each layer must be usable without understanding the next,
   and must not paint the next into a corner.
3. **Security, speed and beginner-friendliness are simultaneous
   constraints**, per the binding priority order already
   agreed (execution speed, security, safety, compiler
   performance, start-up — with security/safety never traded
   away for speed). A feature that is fast but unsafe, safe
   but incomprehensible, or friendly but incapable of scaling
   fails this ADR.

## The four tests for every significant decision

Before adopting a syntax, semantic or architectural choice,
ask:

1. **Beginner test:** can a first-week programmer read it and
   guess what it does? Are its errors explainable in one
   plain sentence?
2. **Scale test:** does it still work in a 100,000-line,
   multi-module application — names, versions, refactoring,
   compile times — and in a 60fps game loop?
3. **Security test:** what can untrusted or buggy code do
   with it? Capabilities stay unforgeable host handles; no
   arbitrary eval, raw pointers or native FFI by default;
   any escape hatch is explicit, capability-gated and
   auditable.
4. **Speed test:** what is the measured cost, on Termux and
   Linux, and does the design leave room for bytecode/native
   optimisation later without changing semantics?

A decision that fails a test is not automatically rejected —
but the failure is recorded in its ADR, not discovered years
later.

## Doors that must stay open from the start

These are cheap to keep open now and expensive to retrofit:

- **Host abstraction.** Terminal, Linux desktop, Android and
  a future game host (window, input, frame loop, audio,
  assets) are hosts behind one semantic core. `show` already
  works this way (ADR 0002).
- **Modules and packages.** Local modules first, but naming,
  visibility and versioning designed so a package ecosystem
  and mammoth multi-team codebases are possible.
- **Types that scale.** Local inference for beginners,
  explicit public contracts for large codebases, no silent
  lossy conversions, no implicit `Any`.
- **Memory model.** Automatic management (GC vs reference
  counting still open) tested against closures, dynamic
  objects, async tasks, subscriptions, cycles — and game
  frame budgets (pause behaviour matters at 60fps).
- **Concurrency.** Structured tasks/events first (core
  feature); true parallelism later without data races by
  default.
- **FFI boundary.** Games and mammoth apps eventually need
  native libraries. The boundary is designed as
  capability-gated and unsafe-marked, never ambient.
- **Tooling.** Formatter, language server, debugger, profiler
  and package manager are part of "mammoth", not afterthoughts;
  the compiler is built as a library with stable diagnostics
  and spans so tools can sit on it.
- **Performance path.** Interpreter → bytecode → optional
  native, semantics unchanged, each step justified by
  measurements (benchmarks from the calculator, then a game
  loop, are the evidence).

## Proof applications, stage-gated

Ambition is staged so each stage proves the next is possible:

1. Scientific calculator (agreed first application): numerics,
   engine/UI split, Linux + Android.
2. A real desktop/Android app: UI, events, async, storage,
   capabilities.
3. A 2D game slice: frame loop, input, assets, audio,
   performance under a frame budget.
4. A large multi-module application: packages, tooling,
   compile-time and refactoring at scale.

Non-goals in the v0.2 guide (custom renderer, JIT, LLVM,
self-hosting, registry, native plug-ins) remain **stage
gates, not permanent bans**: each is revisited when a proof
application demands it and measurements justify it.

## Honest limits

This ADR records direction, not a promise of timelines.
Games and mammoth applications need an ecosystem and tooling
that take years, and work is ad hoc. What this ADR guarantees
is narrower and enforceable: no early decision may quietly
make the advanced end impossible, unsafe or slow, and no
advanced feature may make the beginner end harder to start.
