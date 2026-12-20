# ADR 0032 — Memory model: host refcounting + live-heap budget

Date: 20 Dec 2026. Status: decided; budget module implemented
standalone (`crates/tango-runtime/src/memory.rs`, 9 unit tests),
Wired in 1.2.0: budget shared into task/subscription interpreters, large bindings/append charge approximate retained bytes, exact deep estimate near the limit, aggregate program test TC108. Session budget is fresh per execute/tap (globals re-estimated), not persistent. Do not claim otherwise.

## Evidence (measured 20 Dec 2026, release, this VM, not phone)

Counting global allocator around `run_source`, peak live delta:

| Program | Allocated total | Peak live |
| --- | ---: | ---: |
| `tools/checker.tc` checking itself | 10,534 MiB | 64 MiB |
| `tools/frontend.tc` on itself | 1,535 MiB | 16 MiB |
| text building 20,000 (`out = out + "x"`) | 802 MiB | 0.1 MiB |
| append 10,000 | 21 MiB | 1.8 MiB |
| one list of 1,000,000 Int | 2,010 MiB | 112 MiB |
| 100 lists of 10,000 Int (same item count) | 2,137 MiB | 175 MiB |

`size_of::<Value>()` is 112 bytes (the inline `Closure`
variant dominates), so one maximum list is ~107 MiB of slots
before payloads, and one maximum map ~214 MiB. Boxing the
closure variant would shrink every slot; noted as future
work, not done here.

Two conclusions are forced by the numbers:

1. A cumulative-allocation budget is the wrong budget. It
   would need a >10 GiB limit to let the checker check
   itself, which protects nothing. The clone-heavy tree
   walker allocates far more than it retains.
2. A live (retained) heap budget fits every measured
   program with room: tools peak at 64 MiB, one maximum
   list at 112 MiB.

## Decision 1: collector = host ownership + refcounting

No tracing GC. Rust ownership drops values deterministically;
the only shared heap values are `List(Arc<Vec<Value>>)` and
`Task(Arc<TaskState>)`, both reference-counted by the host.
No GC pauses in a game frame, no collector to port into the
TangoCode runtime (Phase 2): the host keeps this, like the
sandbox and JNI boundaries.

Cycles: none are constructible today, checked against
`Value` (lib.rs:309) and every mutation site:

- Values are owned trees/DAGs. There are no mutable
  reference cells a program can store into.
- Closure capture clones the scopes snapshot
  (`captured: scopes.clone()`), it does not share them.
  Storing a closure into a list/record it captured charges
  against a copy (`Arc::make_mut` copy-on-write on index
  assignment; record fields are owned), so the result is a
  finite DAG, never a cycle. A closure in globals resolves
  globals by name at call time; globals are not captured.
- `prepare` arguments are evaluated before the `TaskState`
  exists, so a task cannot contain itself. A subscription
  `Timer`/thread holds captured scopes plus the globals
  `Arc`, and globals may hold the task value, but nothing
  points back from `TaskState` to the timer/thread; the
  host reachability ends at stop/cancel-at-exit and scoped
  threads join.
- Therefore refcounting reclaims everything; there is no
  cycle collector to build and no leak class to test beyond
  retained-until-dropped, which the budget tests cover.

Revisit triggers (any one reopens this ADR): mutable shared
cells or self-referential records in the language, FFI/host
handles stored in values, or a TangoCode runtime that cannot
lean on host `Arc`. Then choose weak references, a cycle
collector, or forbid the cycle-forming operation — before
the feature ships, not after.

Known cost, accepted: lookup/capture deep-clone `Text`,
`Record`, `Map` and closure captures (only `List` clones
cheaply). That is a speed cost (see allocated totals), not
a correctness or leak problem.

## Decision 2: aggregate live-heap budget, TC108

- Limit: 256 MiB retained (`MAX_TOTAL_HEAP_BYTES` in
  `memory.rs`). Above one maximum list (~107 MiB slots)
  and the checker peak (64 MiB) so it does not silently
  shrink ADR 0026 promises; below three maximum lists or
  27 maximum texts, which now stop with TC108 instead of
  summing past every cap toward an OOM kill. A maximum map
  (~214 MiB slots) fits alone but leaves little room: the
  aggregate binds before the per-value cap there, stated
  plainly.
- One budget per run; per session for the shell, because
  session globals are retained across taps (a per-tap reset
  would let globals escape the budget). Frame temporaries
  are charged only while retained and released on drop, so
  a game loop does not accumulate (tested: 100,000 frames).
- The budget is shared by cloning into task/subscription
  threads (`Arc` counter, CAS charge, never overshoots).
  It must not be thread-local like `FUEL`: per-thread
  budgets would amplify exactly as fuel does (threat model
  residual risk).
- Charging is by RAII `Reservation`: kept with the retained
  value (closure capture, task arguments, subscription,
  session globals), released on drop, `resize` for in-place
  growth with failed growth leaving the old charge intact.
- Estimates are logical retained bytes from
  `memory::estimate`, with the caller passing
  `size_of::<Value>()` so the module cannot drift from the
  value layout. Saturating arithmetic throughout: a huge
  estimate is refused, never wrapped small.
- Exhaustion reuses TC108 with one plain message from
  `BudgetExceeded` ("kept too much in memory at once..."),
  mapped to a `Diagnostic` at the growth site's span.
  Per-value caps (list/map 1,000,000, text 10,000,000) are
  unchanged and still checked first where they already are.
- Not counted, stated honestly: program AST, host output
  lines, shell page/JS, allocator overhead/fragmentation,
  and expression temporaries (bounded by per-value caps,
  fuel and call depth). This is a retained-heap budget,
  not an RSS guarantee.

## Module implemented (standalone, no lib.rs edit)

`crates/tango-runtime/src/memory.rs`: `MemoryBudget`
(clone-shares, `try_reserve`/`used`/`remaining`),
`Reservation` (drop releases, `resize`), `BudgetExceeded`
(code TC108), `estimate::{text,list,map,record,captured,
total}`. No crate dependencies. 9 permanent unit tests:
exact-limit/TC108, aggregate of individually-legal texts,
zero/huge saturation, resize atomicity, closure captures
retained until dropped, task+subscription release on
await/stop over 1,000 cycles, game-frame loop never
accumulates, 16 threads sharing one budget never overshoot,
estimates against the measured 112-byte slot. Verified with
`rustc --edition 2021 --test` (9 passed) because the module
is declared in `lib.rs` (another agent
was editing that file).

## Wiring (landed 1.2.0, original hook below)

1. Declare `pub mod memory;` and map refusal at growth
   sites: `Diagnostic::new(codes::MEMORY_LIMIT,
   err.to_string(), span)` (reuse `memory_limit`'s shape,
   lib.rs:600).
2. Add `budget: memory::MemoryBudget` to `Interpreter`
   (lib.rs:724) and `Session` (lib.rs:759).
   `execute_with_globals_scheduled` (lib.rs:826) takes the
   budget: fresh `MemoryBudget::new()` for a run, the
   session's own clone for `Session::start`/`tap`/`reset`
   (reset = fresh budget with fresh globals). Clone it into
   every other `Interpreter` literal: deterministic handler
   (lib.rs:961), deterministic task (lib.rs:1018), real
   `when` thread (lib.rs:1767), real `start` thread
   (lib.rs:1868).
3. Hold reservations with retained roots:
   `TaskState` (lib.rs:336) for prepared arguments,
   `Timer` (lib.rs:645) and `PendingTask` (lib.rs:658) for
   subscription/task captures, an `Arc<Reservation>` field
   on `Value::Closure` for its capture (lib.rs:328; `Arc`
   so `Value: Clone` survives — lookup clones share the
   charge, creation is what is charged), and one
   `Reservation` in `Session`/`Interpreter` resized to a
   deep estimate of globals+scopes at top-level
   binding/assignment and after each tap. The deep estimate
   lives in lib.rs (it knows `Value`), dedupes shared
   `Arc` lists by pointer, and passes
   `size_of::<Value>()` to `memory::estimate`; add a test
   asserting that size against the module tests' 112.
4. Charge before retaining, refuse with TC108 at that
   span, never retain-then-check. Keep every ADR 0026
   per-value check as-is.
5. Program-level permanent tests before claiming
   enforcement: many retained maximum-ish texts/lists
   aggregate to TC108 while each is under its cap; closure
   captures in a loop; prepared tasks + subscriptions
   retained then released; a Breakout-style frame loop over
   many taps stays under budget; checker/frontend parity
   suites still pass and their timing is re-measured (the
   globals deep-estimate must not make top-level statements
   quadratic — if it does, estimate only when the new value
   is large or on a counter, and record the threshold here).

## Consequences

Threat-model residual "caps are per value, not a total heap
budget" closes only when step 5 passes; update
`docs/security/threat-model.md` then, not before. Fuel
amplification across tasks remains open and separate.
