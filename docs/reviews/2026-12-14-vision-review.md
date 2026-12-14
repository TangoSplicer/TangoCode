# Critical review against the vision — 14 December 2026

Jason's vision (ADR 0003): one language from the very simple to
the very advanced — simple calculator to game design and
mammoth applications — maintaining security, speed and
beginner-friendliness. Reviewed after slice 2d (0.5.0):
84 tests, 4 crates, ~4,400 lines of Rust, zero dependencies,
CI on Linux x86-64/ARM64 and Windows, device-verified in
Termux through 2c.

## Where we genuinely stand

Layer 0 (first program) exists and is coherent: `show`,
`define`/`change`, Text, Bool, `if`/`while`, functions,
Decimal/Float64. Layer 1 (real programs) is partial: types
and functions yes; collections, records, modules, Result no.
Layers 2–3 (applications, advanced) do not exist yet: no
input, no file/UI capability, no async/`when`, no packaging.
That is the plan working, not drift — but it means the vision
is currently a direction with good foundations, not evidence.

## Beginner test — mostly passing, three real gaps

Passing: plain verbs, teaching diagnostics with spans and
did-you-mean, `7 / 2 = 3.5`, `0.1 + 0.2 = 0.3`, no truthiness,
no silent mixing, semantic errors before any output.

Gaps, in order of pain:
1. **No input.** A beginner cannot write a program that asks
   anything. The calculator proof app forces this soon.
2. **No text interpolation / multi-value show.** Building
   messages means `+` chains and conversions that do not
   exist yet (`Text + Int` is an error with no remedy offered
   beyond "show them separately"). This will bite in the
   calculator UI.
3. **Function headers are verbose** (`function f(x: Int) -> Int`)
   and functions must be defined before use with no mutual
   recursion. Fine for contracts; heavy for a first function.
   Inference for private functions is still undecided.

Also honest: beginner-friendliness is judged by Jason and
Muse only. That was Jason's call and it is recorded, but it
means zero external evidence. First real user feedback,
whenever it exists, outranks our judgement.

## Scale test — the weakest area today

- Single file only. No modules, no collections, no records:
  a 100-line program is already awkward; 100k lines is not
  yet a meaningful claim.
- Mutable globals visible inside every function. Convenient
  now, a refactoring hazard at scale, and it will interact
  badly with async tasks sharing state.
- Interpreter resolves names through HashMap scopes and clones
  values (including Text) on every lookup. Fine for scripts;
  a 60fps game loop would not survive it. Bytecode with
  resolved slots is the planned answer, but there are **no
  benchmarks yet**, so "speed" is currently unmeasured.
- Recursion cap 256 and loop cap 1,000,000 are safety bounds
  that will eventually reject legitimate large programs.
  They need to become configurable fuel, not constants.
- No formatter, LSP, debugger or package story. Tooling is
  where mammoth applications live or die; compiler-as-library
  with stable diagnostics keeps the door open, nothing more.

## Security test — safe largely by absence

Passing: checked arithmetic everywhere, bounded parser
nesting/recursion/loops, no eval/FFI/pointers, non-finite
Float64 rejected, diagnostics instead of panics, zero
dependencies (no supply chain).

Honest limits: there is no I/O at all, so capabilities are
untested design. Memory is unbounded (Text joining in a loop
can allocate without limit; there is no total fuel or memory
budget). No sandbox claim is made or should be. The first
capability (input/files) is where security becomes real and
needs its own ADR with a threat model.

## Speed test — compile speed proven, runtime unmeasured

Proven: clean build ~4.8s on the VM, ~3.2s compile in Termux
for 78 tests; zero dependencies keeps this true. Unproven:
program execution speed and start-up. Tree-walking with
HashMaps is the slowest reasonable design; Decimal on i128
is exact but not fast, correctly kept off the Float64 path.
Before bytecode, we need a benchmark harness (fib, loop sum,
text building, Decimal ops) so the decision is measured,
per the guide's priority order.

## Process

Strengths: ADR per significant decision, tests with every
slice, three-platform CI, device verification before tagging,
reference kept current. Risks: guide v0.3 is overdue relative
to decisions taken (ADRs carry the truth for now); CLA parked
is fine while Jason is sole author and must be revisited
before any outside contribution; name/trademark unaddressed;
bus factor is Jason plus an AI.

## Recommendations, in order

1. Slice 2e Result/match as planned — error values are the
   calculator's spine.
2. Calculator engine next, and let it force: power/root/trig
   with degrees/radians, input, text formatting. That is the
   first proof gate; do not drift into async before it.
3. Benchmark harness before any bytecode work.
4. Collections + records + local modules before async —
   async without data structures proves little, and modules
   settle what "public" means for inference/contracts.
5. Total fuel/memory budget design alongside first I/O
   capability ADR.
6. Guide v0.3 once the calculator engine exists, from
   evidence.

Verdict: foundations match the vision; nothing built so far
closes the advanced doors, and the beginner layer is real.
The risks are not in what exists but in sequencing — proof
apps and measurements must keep arriving, or "mammoth" stays
a slogan.
