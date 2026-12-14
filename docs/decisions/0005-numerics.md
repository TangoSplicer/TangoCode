# ADR 0005: Numeric types and division

Status: **accepted** by Jason 14 December 2026. Slice 2d implements it. The scientific
calculator depends on it.

## Context

TangoCode today has one numeric type: `Int`, checked `i64`,
overflow is TC101. Division does not exist yet. The guide
requires `Decimal` and `Float64` with explicit conversion, no
silent mixing, explicit degree/radian quantities, and defined
handling of domain errors, division by zero, overflow,
non-finite results and precision loss. Beginner test: `7 / 2`
and `0.1 + 0.2` must not surprise. Scale test: games and large
apps need fast `Float64`. Security test: no silent wraparound,
no NaN quietly poisoning results.

## Recommendation

1. **`Int` stays checked `i64`.** Overflow remains a diagnostic,
   never a wrap. (Later, sized ints can be added; `Int` is the
   default whole number.)
2. **Fractional literals are `Decimal`.** `0.1 + 0.2` is exactly
   `0.3`. Decimal is a scaled integer (i128 coefficient), up to
   28 significant digits; operations that would exceed that
   round half-to-even, and that rounding is documented, not
   hidden. Display trims trailing zeros (`3.50` shows `3.5`).
3. **Division `/` always gives `Decimal`.** `7 / 2` is `3.5`,
   never `3`. Integer remainder is `%` (`7 % 2` is `1`), Int
   only. Division by zero is a plain diagnostic (TC104) for now;
   when `Result` lands in 2e, calculator operations can return
   it as a value instead.
4. **`Int` promotes to `Decimal` exactly** (`1 + 0.5` is `1.5`).
   No other silent mixing: `Decimal + Float64` is a type error
   teaching the conversion.
5. **`Float64` is explicit.** Reached by conversion
   `Float64(x)`; `pi` and `e` are Float64 constants. Trig and
   other scientific functions take and return Float64 (with
   explicit `degrees`/`radians` quantities, decided with the
   calculator). Operations producing NaN or infinity are
   diagnostics (TC105), not silent values; domain errors like
   `sqrt(-1)` likewise.
6. **Conversions are named and checked.** `Decimal(x)`,
   `Float64(x)`, and `Int(x)` — the last only when the value is
   a whole number in range, otherwise a diagnostic teaching
   `round`/`floor` (which arrive with the calculator).
7. **Literal forms:** `1_000` underscores allowed; exponent
   form `1.5e3` is Decimal. No hex/binary yet.
8. **Annotations checked:** `define score: Int = 14` is allowed
   and checked; annotation is optional everywhere except
   function parameters/returns (already explicit). Inference
   for private functions waits for modules, so "public" has a
   meaning first.

## Alternatives considered

- **Float64 default for fractions** (Python/JS style): fast and
  familiar, but `0.1 + 0.2 != 0.3` is the classic beginner trap
  and money maths is wrong by default. Rejected for the default;
  Float64 remains one conversion away.
- **Int division truncates** (C/Rust style): `7 / 2 = 3`
  surprises every beginner and calculator user. Rejected.
- **Arbitrary-precision Decimal**: exact at any size, but
  unbounded memory/time is a security and speed liability.
  Bounded 28 digits with documented rounding instead.
- **A single `Number` type**: hides precision choices the guide
  explicitly wants visible. Rejected.

## Consequences

- Zero external dependencies kept: Decimal is implemented in
  the runtime on i128; Float64 is Rust `f64` behind checked
  operations.
- Calculator engine can be written in TangoCode: Decimal for
  exact arithmetic, Float64 for trig/logs, domain errors as
  diagnostics until Result (2e) makes them values.
- Games use Float64 explicitly; no Decimal cost on hot paths.
