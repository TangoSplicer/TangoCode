# TangoCode language specification (start)

Status: **started 0.103.0, not complete.** This is the stability-phase
spec the roadmap requires; sections marked TODO are not yet frozen
and must not be relied on. Where this disagrees with live code and
tests, code wins and this file is fixed in the same slice.

## Words

`define` (never changes), `change` (may change), `show(value)`,
`ask("...")`, `function name(x: Int) -> Int { ... }` (final
expression is the result; `return` exits early), `if`/`else`,
`while`, `for each`, `break`, `continue`, `match` with `=>`,
`success`/`failure`, `some`/`none`, `try`, `when`, tasks
`prepare`/`start`/`stop`/`await`, `use "file.tc"`, `use stdlib text`,
`public` (function/record/define), `record`, `allow files`, `and`/`or`/`not`, `true`/`false`.
Comments: `#` and `//` both lex — spelling decision still Jason's,
not frozen. TODO: full grammar productions.

## Types

Int (checked, overflow is TC101, never wraps), Decimal (exact,
division always Decimal), Float64 (explicit only, no silent mixing),
Text (interpolation `"Hello {name}"`), Bool, List, Map (Text/Int
keys), records, Result<T, E>, Option<T>, Angle (degrees/radians),
Duration, Unit. No silent lossy conversion. Equality by contents
incl. Result/Option/Angle/Duration (0.101.0); functions/tasks/Unit
cannot be compared (TC204). Function type `Function<(Int) -> Int>` (0.105.0, ADR 0024): locals infer, function contracts explicit, private inference deferred past 1.0.

## Modules (0.104.0, ADR 0023)

`use "helpers.tc"` imports public function/record/define names
flat; private names are unreachable. `use "helpers.tc" as helpers`
namespaces them (`helpers.double(...)`, `helpers.limit`,
`helpers.Person` type/value/pattern); `use stdlib text as words`
likewise. Same file under two namespaces = two copies; same
namespace merges once. No re-export; parent imports resolve
beside the importing file. Module top level: use/function/
record/define only (TC223); constants immutable, evaluated in
file order; flat clash TC222.

## Bounds (tested, ADR 0026)

Loop 1,000,000 iterations and fuel 50,000,000 statements per
run/tap (TC102), call depth 256 (TC103), parser nesting 128
(TC006), list/map 1,000,000 items and text 10,000,000 bytes per
value (TC108 — a growth guard, not a total heap budget; nested
values can sum past one cap), modules 100/depth 32 (TC225).
Files only after `allow files` + agreement: plain relative
names/subfolders in the program folder; absolute, drive, UNC,
backslash, `..` and any symlink component refused (0.107.0);
read/append refuse past the text cap before loading/growing;
refusal is a failure value, never a crash. Malformed input gives
a diagnostic, never a panic (fuzz-proven 0.102.0). Android JNI
externs never unwind into the JVM. Not claimed: sandboxing
untrusted code (residual risks: docs/security/threat-model.md).

## Diagnostics

First error only. Every code: TC001, TC002, TC003, TC004, TC005, TC006, TC007, TC008, TC009, TC010, TC011, TC012, TC013, TC014, TC015, TC016, TC017, TC018, TC019, TC101, TC102, TC103, TC104, TC105, TC106, TC107, TC108, TC109, TC201, TC202, TC203, TC204, TC205, TC206, TC207, TC208, TC209, TC210, TC211, TC212, TC213, TC214, TC215, TC216, TC217, TC218, TC219, TC220, TC221, TC222, TC223, TC224, TC225, TC226, TC227, TC228, TC229.
Full plain explanations and retired marks: docs/errors.md
(`tango explain <code>` prints the same text).

## TODO before this spec can freeze

Grammar productions;
stdlib surface per module; async/task semantics detail; comment
spelling; guide v0.3 refresh to match.


0.106.0: `maybe_first`/`maybe_last` return `Option<T>` for simple absence; `first`/`last`/`remove` keep `Result` where the reason matters. `reverse(list)` is generic. Collections: `maybe_largest`, `maybe_smallest`, `sum_decimals`, `reversed_text` (ADR 0025).

0.107.0: security bounds stated/tested incl. symlink sandbox (ADR 0026).
