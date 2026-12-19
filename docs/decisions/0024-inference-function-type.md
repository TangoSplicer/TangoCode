# ADR 0024 — Inference: explicit contracts + Function type

Status: accepted for stability phase, 0.105.0.

## Decision

- Local `define`/`change` infer from first value; annotation optional and checked.
- Function and closure parameters and result stay explicit for 1.0, public and private. This is the contract a beginner can read, and it keeps forward references, mutual recursion and module boundaries simple and stable.
- Private-function inference is explicitly deferred past 1.0. Inferring it safely needs whole-program/recursion rules; guessing would risk freezing wrong semantics.
- A function value can now be written as a type:
  `Function<(Int) -> Int>`, `Function<() -> Unit>`,
  `Function<(Int, Text) -> Bool>`. It works in define/change
  annotations, parameters, results, and nested types such as
  `List<Function<(Int) -> Int>>`. Parameter types cannot be Unit;
  result may be Unit. Mismatches are ordinary type diagnostics.
- Empty list/map literals take their type from the expected type,
  including nested positions (for example
  `Map<Text, List<Int>>` value `[]`); without expected type they
  remain a teaching diagnostic rather than a guessed type.

## Why

Roadmap Must item required building inference or deferring it in
an ADR. The missing usable piece was naming a function type when
passing/storing closures; internal checking already had that type.
Adding the written form is small, backwards compatible, and does
not change call syntax. Private inference is convenience, not a
stability blocker, and is parked rather than half-built.
