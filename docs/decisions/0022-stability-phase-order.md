# ADR 0022: Stability phase order — language, testing, then less reliance

Status: **accepted** by Jason 18 Dec 2026 ("Go with that"), after
v0.100.0 Breakout. Jason's direction: finish implementing, get the
language to stable ground, focus on less reliance on other
languages, adequate testing across all areas. Jason also said no
to 1.0 yet — not realistically there.

## Decision

Order of work from 0.101.0:

1. **Stable language first.** Freeze core semantics, close the
   gaps in `docs/roadmap-to-1.0.md` (inference decision, equality,
   modules minimum, error consistency, comment-spelling decision,
   stdlib minimum), write the spec. The roadmap's Must list is the
   1.0 cut line; anything not on it is after 1.0 by default, so
   "finish implementing" cannot sprawl forever.
2. **Testing woven in, not bolted on.** Every slice lands permanent
   table-driven tests (existing rule), plus the missing classes:
   fuzz/property for lexer/parser, examples run in CI, coverage
   measured, riskiest untested paths named.
3. **Less reliance last where possible.** Stdlib/tools already in
   TangoCode; compiler front end in TangoCode only once the
   language it is written in is frozen, behind the same tests,
   Rust as bootstrap until parity (ADR 0013). Shell glue shrinks
   to the narrow boundary (ADR 0018). Self-hosting an unstable
   language means rewriting twice — that is why this is third,
   not first.

Packages/scale after stability; 3D after 2D is genuinely good and
after 1.0. Bytecode only if measurements demand it.

## First slice under this ADR (0.101.0)

Equality completed: `Result`, `Option`, `Angle` and `Duration`
compare by contents with `==`/`!=`, recursively (nested
Result/Option/List/Map/Record payloads included). Runtime already
could compare these values; semantics rejected them — an
inconsistency, now fixed in both layers. Functions, tasks and
Unit have no honest equality, so comparing them — even nested
inside a list/map/record/Result/Option — is TC204, replacing the
previous silently always-false for e.g. a list of closures.
Ordering (`<` etc.) is unchanged: Result/Option do not order.
Int/Decimal mixed equality is unchanged (ADR 0005).

## Four tests (ADR 0003)

- Beginner: `some(1) == some(1)` does what it looks like; the
  error for comparing functions says compare, in plain words.
- Scale: one equality rule for every value type, written in the
  roadmap/spec, instead of per-type surprises.
- Security: no new surface; rejecting nonsense comparisons early.
- Speed: tagged-value compare, zero dependencies.
