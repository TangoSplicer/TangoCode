# ADR 0008: Scientific calculator engine

Status: **accepted** by Jason 14 December 2026: engine in TangoCode, `ask(...)` input word, Angle type now, and make it an advanced calculator. Work order 2
complete (2e device-verified, v0.6.0). Vision review sequencing:
calculator engine next — first proof gate, before async.

## Recommendation in short

Build the engine **in TangoCode itself** (`apps/calculator/`), on a
small set of new built-in maths functions. That proves the language
can write a real program, and every gap it hits is a language gap
worth fixing. No UI yet; the engine is exercised by tests and a
small terminal driver. Android/desktop interfaces come with the
proof-app stage (ADR 0006).

## What the engine needs from the language

1. **Maths built-ins (Float64):** `power(base, exponent)`,
   `square_root(x)`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
   `log10`, `ln`, `exp`, `round`, `floor`, `absolute(x)`.
   Plain words where the symbol is jargon (`square_root`,
   `absolute`); standard short names where they are the word
   everyone learns (`sin`, `ln`). Domain errors (sqrt of negative,
   log of zero) return `Result<Float64, Text>` failure — never a
   crash, never NaN shown to a user.
2. **Angles are explicit quantities:** `degrees(30)` and
   `radians(pi / 2)` construct an `Angle` value; `sin` takes an
   `Angle`, so `sin(30)` is a type error teaching
   `sin(degrees(30))`. No hidden degree/radian mode — the classic
   calculator trap, designed out. Inverse trig returns `Angle`;
   `in_degrees(angle)` / `in_radians(angle)` read it back.
3. **Factorial in TangoCode**, not built in: recursion already
   works, `0! = 1`, negative/non-whole input is a failure Result.
   Operator `!` deferred — word `factorial(x)` first.
4. **Percent as a function:** `percent(50)` is 0.5 Decimal-exact;
   `50%` operator syntax deferred until collections settle
   operator design.
5. **Power operator deferred:** `power(2, 10)` word form first;
   `^` vs `**` decided with evidence from writing the engine.
6. **Input:** engine functions take values; a terminal driver
   needs reading a line. Recommend `ask("prompt") -> Result<Text, Text>`
   host built-in (first input capability, through the Host trait,
   so Android/desktop hosts supply their own). Text-to-number
   parsing: `parse_decimal(text) -> Result<Decimal, Text>`.
7. **Text formatting:** `text(value)` converts any value to Text
   (what `show` displays), so results can be joined into sentences
   — fixes the vision-review gap where `Text + Int` errors with
   no remedy.

## Engine scope (guide requirements)

`+ - * /`, percent, powers, roots, trig/inverse trig, log10, ln,
exp, factorial, pi/e, grouping/precedence (language already).
Decimal for exact arithmetic, Float64 for scientific functions,
explicit conversion between. Errors as Results with plain
messages. Tests: `0.1 + 0.2 = 0.3`, `2 + 3 * 4 = 14`,
`(-3)^2 = 9` via power, `factorial(0) = 1`, sqrt(-1) failure,
divide-by-zero failure, `sin(degrees(30)) ≈ 0.5`,
`sin(radians(pi / 2)) ≈ 1`.

Later only: complex numbers, matrices, statistics, symbolic
algebra, unit conversion.

## Four tests

- **Beginner:** words mean what they do; angle trap impossible;
  errors are sentences.
- **Scale:** engine in TangoCode stresses functions/Result/Decimal
  the way a real app will; gaps found here fix the language.
- **Security:** first input capability goes through Host trait —
  capability boundary exercised, threat note in ADR.
- **Speed:** Float64 maths is native; Decimal exact path separate.

## Open points for Jason

1. Engine in TangoCode (recommended) or Rust with TangoCode shell?
2. `ask(...)` as the input word, or `read_line` / `prompt`?
3. Angle type now (recommended) or plain Float64 + mode flag?
4. Anything else the calculator must do first?
