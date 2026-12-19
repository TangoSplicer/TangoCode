# ADR 0025 — Stdlib minimum: Option for absence

Date: 19 Dec 2026. Status: accepted for 0.106.0.

## Decision

- Simple absence is `Option`: new generic built-ins
  `maybe_first(list)` / `maybe_last(list)` return `Option<T>`
  (`some(value)` / `none`), for any element type.
- `first` / `last` keep returning `Result<T, Text>` unchanged —
  existing programs and the teaching message ("this list is
  empty") do not break. `remove` stays Result: its failure has a
  reason worth reading (index outside the list).
- `reverse(list)` is a generic built-in returning a new list;
  the original is unchanged (copy-on-write lists).
- Collections stdlib (in TangoCode) gains `maybe_largest`,
  `maybe_smallest` (Option), `sum_decimals`, `reversed_text`.
  Int helpers stay; user generics remain after 1.0 (roadmap),
  so typed variants are the honest minimum, not a pretence of
  generics.
- Every stdlib module (text, collections, maths, screen, game)
  is example-tested in the permanent test suite.

## Why

Roadmap Must: Option used where it fits, collections not
Int-only where generics allow, each module example-tested.
Built-ins are already generic (`length`, `append`, `filter`,
`map`); extending that pattern is smaller and safer than
inventing user generics before 1.0.
