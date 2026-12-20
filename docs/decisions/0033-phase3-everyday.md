# ADR 0033 — Phase 3 everyday: scale proof, packages, inference, diagnostics

Date: 20 Dec 2026. Status: scale proof written and run locally
(`cargo run --quiet -- run apps/scale/main.tc` from the repo root);
CI and Jason device/Termux verification owed. This ADR records
the three Phase 3 decisions the roadmap (`docs/roadmap-post-1.0.md`)
gated on that proof. It changes no language semantics.

## The scale proof: `apps/scale/`

A small shop's inventory and orders — catalogue, stock
reservation, customers and loyalty tiers, order pricing with
discount/delivery/VAT, picking lists, end-of-day reorder report.
Nine files, 478 lines: `main.tc` plus eight modules (`money`,
`catalogue`, `customers`, `stock`, `orders`, `pricing`,
`fulfilment`, `report`), every one imported with
`use "….tc" as name`. No `allow files`, no file or network
access, no input: the same run always prints the same report
(3 orders accepted, 1 refused for insufficient stock, takings
£84.08, 70 units left, five reorder notes).

What it exercised, deliberately:

- **Namespaces everywhere, including diamonds.** `catalogue` is
  used under the same namespace by five files (`main`, `stock`,
  `orders`, `fulfilment`, `report`) and merges once (ADR 0023);
  record types cross module boundaries in signatures
  (`orders.Order`, `customers.Customer`, `stock.StockLine`)
  without any file needing flat names.
- **`public define` as the constants story.** 20 exported
  constants (VAT rate, delivery threshold, loyalty thresholds,
  reorder batch, van capacity, …), each owned by the module
  whose rule it is, read through its namespace. No magic number
  is copied between files, and there is no shared mutable state:
  stock is a value, and reserving returns a new list or a
  `failure`, so a refused order cannot half-empty the shelves.
- **Privacy.** Private helpers stay private, including two
  modules (`stock`, `orders`) each having their own private
  `line` function with no clash.
- **`Result`/`try` for domain failure.** Unknown sku/customer,
  empty order, insufficient stock are failure values with plain
  reasons, handled once in `main`.

Friction found while writing it is recorded under Diagnostics
below; nothing in the proof needed a language change to finish.

## Decision 1: packages are not demanded — do not build them yet

The roadmap rule was "only what the scale proof demands". The
proof demands nothing beyond relative `use … as …`:
one repository, modules beside the program, namespaces ending
collisions, `public define` ending copied constants. A package
system would add versioning, resolution, fetching and a
supply-chain security design (capabilities, no silent network)
to solve a problem no real TangoCode program has yet.

Revisit triggers (any one reopens this): code shared between
two of Jason's projects by copying files; a third-party library
someone wants to depend on; two versions of one module needed
in a single program; publishing for other people. If that day
comes, the shape is already constrained by the roadmap:
local-first, no registry until a real need, security design
before any fetching.

## Decision 2: private-function inference stays deferred

ADR 0024 deferred private-function inference past 1.0 and
Phase 3 was the revisit. The scale proof is the evidence, and
it points the other way: the explicit contract on every
function — public and private — is what makes eight modules
readable without opening each one. `pricing.quote(order:
orders.Order, person: customers.Customer) -> Result<Quote,
Text>` is documentation a beginner can trust, and the private
helpers are few and small, so the annotation cost is low.
Local `define`/`change` already infer from the first value,
which is where most values live.

Building it now would also be the expensive kind of inference:
whole-program rules for recursion and mutual recursion, module
boundaries where the contract is the point, and parity work in
the TangoCode checker (ADR 0031) for every new diagnostic.
Guessing wrong would freeze semantics a later, better design
could not take back.

Revisit triggers: real code (not symmetry) showing repeated
annotation burden — for example many small private helpers
whose types are obvious from one call site — or a generics
decision (Phase 6) that changes what a contract can say.
Until then: explicit stays, and the guide teaches it as a
feature, not a missing one.

## Decision 3: diagnostics — one error, but it must point at the right place

First-error-only stays the rule for Phase 3; multi-error
reporting is not built. The proof produced the reason, and it
is not the one the roadmap guessed ("beginners trip on
fix-one-rerun cycles"): while writing the app, a
continuation-line mistake inside a module (a string built with
`+` at the start of the next line, where statements end at the
newline) was reported as TC003 against a line of `main.tc`
that was not the faulty code. One clear error in the wrong
file costs more than three errors in the right one — it sends
the reader to innocent code.

So the Phase 3 diagnostics work, in order:

1. **Correct attribution in multi-module programs**: the file,
   line and span of the single reported error must be where the
   mistake is, for parse and check errors alike, with a
   permanent test using a faulty module imported by a clean
   `main`. (Found by this proof; the fix is its own slice —
   this ADR and the proof change no compiler code.)
2. **Wording stays one plain sentence** with the existing
   code + span + message parity standard (ADR 0029/0031);
   no new codes without catalogue and parity-corpus entries.

Multi-error reporting is re-deferred to Phase 5, where the LSP
is the consumer that actually wants a list of diagnostics, and
where error-recovery rules can be designed against the
parity-proven front end and checker instead of guessed.
Revisit earlier only on evidence: beginners demonstrably
stuck in fix-one-rerun cycles on real programs, not on
principle.

## Consequences

- Phase 3's remaining everyday work is the stdlib gaps (JSON,
  dates, random, physics maths); packages, inference and
  multi-error diagnostics leave the phase with written reasons
  and named triggers, not silence.
- The scale proof joins the proof apps that must keep running:
  its output is deterministic, so it can be executed in CI
  with expected output under the coverage programme's
  "cover the TangoCode itself" item. Wiring that up is a
  separate slice; this ADR does not claim it is done.
- Nothing here is device-verified. The app is language-only
  (no shell/Android surface), so Termux suite + this run is
  the proof shape the roadmap asks for, once Jason runs it.
