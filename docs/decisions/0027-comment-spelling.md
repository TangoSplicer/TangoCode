# ADR 0027 — Comment spelling locked

Date: 20 Dec 2026. Status: accepted (Jason's decision).

Jason chose: **both `#` and `//`, with `#` taught first.**

- `#` is the taught, documented-first spelling in the spec,
  guide, examples and new TangoCode code.
- `//` remains valid to end of line for familiarity; it is not
  deprecated and needs no warning.
- Neither spelling nests or starts a block comment. Inside text,
  both are ordinary characters.
- This locks the roadmap Must item; changing it needs a new ADR.
