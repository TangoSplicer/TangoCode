# TangoCode language specification

Status: **frozen since v1.0.0** (tagged Latest a28d8a3, 20 Dec 2026; 1.15.0 local not pushed/tagged blast roadmap ADR 0044, v1.7.1 tagged Latest 40c390f; \r escape 0.113.0) (grammar,
types, every word, every diagnostic code with an example).
Comment spelling is locked by ADR 0027 (Jason, 20 Dec 2026):
both `#` and `//`, with `#` taught first. Where
this disagrees with live code and tests, code wins and this file
is fixed in the same slice. Semantics are frozen by this spec
plus the ADRs in `docs/decisions/`; changing a rule here needs an
ADR, not a quiet edit.

## Grammar

```
program     := statement*
statement   := use | public? (function | record | define)
             | define | change | allow | if | while | for-each
             | return | break | continue
             | name "=" expr | name "[" expr "]" "=" expr
             | name "." name "=" expr | expr
use         := "use" (text | "stdlib" name) ("as" name)?
define      := "define" name (":" type)? "=" expr
change      := "change" name (":" type)? "=" expr
allow       := "allow" "files"
function    := "function" name "(" params? ")" "->" type block
record      := "record" name "{" (name ":" type ","?)* "}"
if          := "if" expr block ("else" block)?
while       := "while" expr block
for-each    := "for" "each" name "in" expr block
return      := "return" expr?
block       := "{" statement* "}"
params      := name ":" type ("," name ":" type)*
type        := "Int" | "Decimal" | "Float64" | "Text" | "Bool"
             | "Unit" | "Angle" | "Duration" | name
             | "List<" type ">" | "Map<" type "," type ">"
             | "Result<" type "," type ">" | "Option<" type ">"
             | "Task<" type ">"
             | "Function<(" (type ("," type)*)? ")" "->" type ">"
expr        := or
or          := and ("or" and)*
and         := not ("and" not)*
not         := "not" not | comparison
comparison  := additive (("=="|"!="|"<"|"<="|">"|">=") additive)?
               (* comparisons never chain: TC016 *)
additive    := term (("+"|"-") term)*
term        := unary (("*"|"/"|"%") unary)*
unary       := "-" unary | postfix
postfix     := primary ( "[" expr "]" | "." name )*
primary     := integer | decimal | text | "true" | "false" | name
             | name "(" args? ")" | "(" expr ")"
             | "[" (expr ("," expr)*)? "]"
             | "{" (expr ":" expr ("," expr ":" expr)*)? "}"
             | name "{" (name ":" expr ("," name ":" expr)*)? "}"
             | "success" "(" expr ")" | "failure" "(" expr ")"
             | "some" "(" expr ")" | "none" | "try" expr
             | "prepare" expr | "start" expr | "stop" expr
             | "await" expr
             | "match" expr "{" branch+ "}"
             | "function" "(" params? ")" "->" type block
             | "when" expr block
branch      := pattern "=>" (expr | block)
pattern     := "success" "(" name ")" | "failure" "(" name ")"
             | "some" "(" name ")" | "none"
             | name "{" (name ":" name ("," name ":" name)*)? "}"
             | "_"
args        := expr ("," expr)*
```

Statements end at a newline or `;` (semicolons optional). Names
are ASCII letters, digits and `_`, not starting with a digit.
Integer literals may use `_` separators; decimal literals are
exact (see Types) and may use exponent form. Text is double-quoted
with escapes `\n \r \t \" \\` only (anything else TC011; `\r` added 0.113.0) and
interpolation `"Hello {name}"` (`{{`/`}}` are literal braces).
Comments run to end of line. Both spellings are locked
(ADR 0027): `#` is taught first and used in examples and new
code; `//` is also valid for familiarity. Neither nests, and
inside text both are ordinary characters.

An `if`/`else` as a function's final statement gives the branch
values as the result; `if` is not a general expression elsewhere.

## Words

`define` (never changes; reassigning is TC202), `change` (may
change with `name = ...`), `show(value)` (exactly one value,
gives Unit), `ask("...")` (Result<Text, Text>), `function`,
`return`, `if`/`else`, `while`, `for each x in list`, `break`,
`continue`, `match`/`=>`, `success`/`failure`, `some`/`none`,
`try`, `when every(duration) { ... }` / `when after(duration)`,
tasks `prepare`/`start`/`stop`/`await`, `use`, `public`,
`record`, `allow files`, `and`/`or`/`not` (short-circuit),
`true`/`false`. Reserved words cannot be names. `each`, `in`,
`as`, `every`, `after`, `allow`, `files`, `stdlib` are plain
names recognised only in those positions.

## Types and values

- `Int`: checked 64-bit; overflow is TC101, never wraps.
- `Decimal`: exact scaled integer (28 significant digits,
  half-to-even rounding where a result cannot be exact);
  division `/` always gives Decimal; `7 / 2` is `3.5`, never 3.
  Int promotes to Decimal exactly in mixed arithmetic and in
  direct comparison (`1 == 1.0` is true).
- `Float64`: explicit only (`Float64(x)`, `pi`, `e`); never mixes
  silently with Int/Decimal in arithmetic; NaN/infinity are
  diagnostics or failure Results, never values. Display is
  friendly (12 significant digits); the stored value is exact
  binary floating point.
- `Text`, `Bool`, `Unit` (result of `show`/`wait`; not a stored
  value), `Angle` (only via `degrees(x)`/`radians(x)`; `sin(30)`
  is a type error teaching `degrees(30)`), `Duration` (only via
  `seconds(x)`/`milliseconds(x)`).
- `List<T>`, `Map<K, V>` (K is Text or Int), records (named
  fields), `Result<T, E>`, `Option<T>`, `Task<T>`,
  `Function<(...) -> ...>`.
- Locals infer their type from the first value; annotations are
  checked. Function/closure parameters and results are always
  written (ADR 0024; private-function inference deferred past
  1.0). Empty list/map need an expected type from annotation or
  context. No silent lossy conversion; `Int(x)`/`Decimal(x)`/
  `Float64(x)` convert numbers only, checked (TC106).
- Lists/maps/records are values: `append`, `put`, index/field
  assignment give a new value; aliases never change.
- Indexing is checked (TC107); map lookup gives a Result.

## Equality (verified complete 0.110.0)

`==`/`!=` compare by contents, recursively, for Int, Decimal,
Float64, Text, Bool, Angle, Duration, List, Map, records,
Result and Option. Map entry order and record field order are
writing order, not meaning: `{"a": 1, "b": 2} == {"b": 2, "a": 1}`
and `P { b: 2, a: 1 } == P { a: 1, b: 2 }` are both true
(fixed 0.110.0; previously false). Direct Int/Decimal comparison
mixes; nested mixing does not silently widen (`[1] == [1.0]` is
TC204 — write both sides the same type). Functions, tasks and
Unit have no honest equality, even nested in a list/map/record/
Result/Option: TC204, never a misleading always-false. Ordering
`<` etc. works for Int, Decimal, Float64 and Text only.

## Result, Option, match, try

`success(v)`/`failure(e)` need a full `Result<T, E>` expected
type (TC212); `some(v)`/`none` need `Option<T>` (TC228). A
Result/Option cannot be dropped or shown (TC215/TC229): `match`
it exhaustively (missing case TC214, wrong family TC213) or pass
it on. `try expr` inside a Result-returning function returns the
failure unchanged; error types must match exactly (TC216).
Simple absence is Option (`maybe_first`/`maybe_last`); failure
with a reason is Result (`first`/`last`/`remove`) — ADR 0025.

## Functions and closures

Forward references and mutual recursion work. The final
expression is the result; `return` exits early; a missing or
wrong-typed result is TC210. Closures capture by value at
creation. A stored closure's type is written
`Function<(Int) -> Int>`; Unit parameters are rejected, Unit
results allowed. Call depth limit 256 (TC103).

## Modules (ADR 0023)

`use "helpers.tc"` at the top of the file imports its `public`
function/record/define names flat; private names are unreachable.
`use "helpers.tc" as helpers` namespaces them
(`helpers.double(...)`, `helpers.limit`, `helpers.Person` as
type, value and pattern); `use stdlib text as words` likewise.
`public define` is an immutable exported constant; module
top level is use/function/record/define only (TC223), constants
evaluate in file order. Same file under two namespaces is two
copies; same namespace merges once. No re-export. Parent-folder
imports resolve beside the importing file. Cycles TC220,
missing TC219, flat clash TC222, use-not-at-top TC224,
100 modules / depth 32 TC225. No packages or registry before 1.0.

## Tasks and events

`prepare work()` makes an unstarted `Task<T>` (arguments
evaluated now); `start t` schedules it; `await t` gives
`Result<T, Text>` and never implicitly starts; `stop t` cancels
cooperatively. Stopped/failed/never-started/already-awaited are
failure values, not crashes; a result is single-use (TC227 for
misuse such as double start). `wait(seconds(3))` pauses.
`when every(d) { ... }` / `when after(d) { ... }` subscribe and
give a handle `stop` ends; a handler fault ends the subscription.
Program exit stops tasks. No deterministic scheduler is promised
(async tests use real short waits; see docs/coverage.md).

## Files and permission

File built-ins work only after `allow files` in the program and
the user's agreement when asked; denied or undeclared is a
failure value, never a crash. Paths are plain relative names or
subfolders inside the program folder; absolute, drive, UNC,
backslash, `..` and any symlink component are refused (ADR
0026). Read/append refuse past the text cap before loading or
growing. `file_exists` is true for regular files only. This is
a guardrail for the user's own programs, not a claim of
sandboxing untrusted code (docs/security/threat-model.md).

## Built-in words

Output/input: `show`, `ask`, `text(value)`.
Numbers: `Int`/`Decimal`/`Float64` conversions, `percent`,
`power`, `square_root`, `log10`, `ln`, `exp` (Result<Float64,
Text>), `sin`/`cos`/`tan` (Angle -> Float64), `asin`/`acos`/
`atan` (Result<Angle, Text>), `round`, `floor`, `absolute`,
`degrees`, `radians`, `in_degrees`, `in_radians`, `pi`, `e`.
Lists/maps/text: `length`, `append`, `contains`, `keys`, `has`,
`put`, `sort` (Int/Decimal/Text lists), `replace` (list ->
Result, text -> Text), `first`/`last` (Result), `maybe_first`/
`maybe_last` (Option), `reverse`, `remove` (Result), `filter`,
`map`, `split`, `join`, `trim`, `upper`, `lower`, `starts_with`,
`ends_with`, `parse_int`, `parse_decimal`.
Time/tasks: `seconds`, `milliseconds`, `wait`.
Files: `read_file`, `write_file`, `append_file`, `file_exists`
(Result<Text, Text> except `file_exists` Bool).
A user definition shadows a built-in of the same name.

## Standard library (written in TangoCode)

`use stdlib text`: `shout`, `whisper`, `repeat_text`,
`count_words`, `characters`, `title_case`, `is_blank`, `lines`,
`words`. `use stdlib collections`: `sum_list`, `average_list`,
`largest`, `smallest`, `count_if`, `doubled`, `positives`,
`reversed_numbers`, `maybe_largest`, `maybe_smallest`,
`sum_decimals`, `reversed_text`. `use stdlib maths`: `square`,
`cube`, `is_even`, `is_odd`, `clamp`, `factorial`, `sign`.
`use stdlib screen`: `page`, `heading`, `paragraph`, `button`
(HTML-escaped). `use stdlib game`: `canvas`, `clear`,
`rectangle`, `circle`, `text`, `beep`, `frame`, `camera_x`,
`screen_x`, `sprite`, plus reusable game words: `clamp_value`,
`steps_for`/`StepPlan`, `held_direction`, scenes
(`Scene`/`scene`/`scene_go`/`scene_tick`/`scene_is`/
`scene_after`), collision (`Box`/`box`/`overlaps`/
`contains_point`/`clamp_box`/`landing_top`/`box_draw`),
entities (`Entity`/`entity`/`entity_box`/`move_entity`/
`patrol_entity`/`hurt_entity`/`heal_entity`/
`entities_overlap`/`entity_draw`/`entities_draw`), tilemaps
(`tile_at`/`tile_solid`/`tile_colour`/`tilemap_solid_at`/
`tilemap_draw`), sound (`note`/`tune`/`sound_effect`) and
save games (`save_text`/`save_value`/`save_game`/`load_game`,
key=value whole numbers through `allow files`), particles,
and whole-pixel slope/platform/trigger/ray/broad-phase/
checksum words (1.8.0). `use stdlib engine` (1.9.0,
opt-in over game, ADR 0038): sprite sheets/animation/
flip/tint, camera follow/zoom/shake/transitions, scene
stack, menus/HUD/dialogs, music/volume/mute and
accessibility settings persisted via the save store,
remappable input/swipe/pinch/gamepad-absent failure,
text levels with spawns/checkpoints, entity-component-
lite, pathfinding, procedural generation, dialogue/
quest checked data, palette checker, performance
overlay, deterministic replay. `use stdlib physics`: vectors,
gravity/springs/friction/bounce, unit types
(`Length`/`Mass`/`Speed`/`Acceleration`/`Force`/`Energy`,
ADR 0037), materials, slopes, raycasts, triggers, moving
platforms, rigid disc bodies, broad-phase, a
deterministic replay checksum, and (1.15.0) joints/
springs, continuous swept collision, sleeping bodies
and islands. `use stdlib testing` (1.15.0): suite/check/
expect_*/report/all_passed. `use stdlib gui` (1.15.0):
validated widgets, column/row/grid layout, tap/focus/key
events, draw commands, plus sandbox `safe_path`/
`safe_asset_name` check words (grant nothing; no network
word exists). `use stdlib assets` (1.15.0): manifest
entry/version/licence/hash validation, manifest text
write/read-back, content verification (checksum, not a
security hash). `use stdlib physics3d` (1.15.0): Vec3/
Mat4, rigid spheres, gravity/plane/sphere collision,
perspective projection to draw commands. 1.16.0 adds:
`use stdlib bytecode` (measured expression/block compiler +
stack-VM subset, constants deduped, step-limit refusal;
not a production compiler), `use stdlib corpus` (48
ported test-corpus cases), gui widget tree/focus/
keyboard words (canvas-drawn, not native), assets
FNV-1a 64 hash (printable-ASCII exact, not a security
hash) + load-pipeline plan, physics3d axis-aligned
boxes + camera, and `use stdlib connected`
(sandbox-gated declaration/allow-list/request-plan
words only; no network execution word exists). Every
stdlib module is example-tested in CI.

## Bounds (tested, ADR 0026)

Loop 1,000,000 iterations and fuel 50,000,000 statements per
run/tap (TC102), call depth 256 (TC103), parser nesting 128
(TC006), list/map 1,000,000 items and text 10,000,000 bytes per
value (TC108 — a growth guard, not a total heap budget; nested
values can sum past one cap), modules 100/depth 32 (TC225),
bounded `ask` input. Malformed input gives a diagnostic, never
a panic (fuzz-proven 0.102.0). Android JNI externs never unwind
into the JVM. Residual risks are named in the threat model
(TOCTOU, per-value not total heap, per-task fuel).

## Diagnostics

First error only, with file/line/column and a caret. Every code
below is explainable with `tango explain <code>`; the plain
explanation text lives in docs/errors.md and `codes::CATALOGUE`
(single source, test-kept in step). Retired codes are never
raised again but stay explainable forever.

| Code | Example that raises it |
|---|---|
| TC001 | `show(2 & 3)` |
| TC002 | `show(99999999999999999999999)` |
| TC003 | `define x =` |
| TC004 | extra writing after program end (retained) |
| TC005 | `show(1` |
| TC006 | expression nested past 128 |
| TC007 | `define = 1` |
| TC008 | `define x 1` |
| TC009 | `show(1) 2` |
| TC010 | `show("open)` |
| TC011 | `show("\q")` |
| TC012 | `show 1` |
| TC013 | a reserved word used as a statement |
| TC014 | `if true show(1)` |
| TC015 | `if true { show(1)` |
| TC016 | `show(1 < 2 < 3)` |
| TC017 | `define x: = 1` |
| TC018 | `function f(x Int) -> Int { x }` |
| TC019 | `show(1.2.3)` |
| TC101 | `show(9223372036854775807 + 1)` |
| TC102 | `while true { }` past the step limit |
| TC103 | recursion past depth 256 |
| TC104 | `show(1 / 0)` |
| TC105 | square root / log domain via built-ins |
| TC106 | `show(Int(9999999999999999999.0))` |
| TC107 | `define xs = [1]\nshow(xs[5])` |
| TC108 | a list/map/text grown past its cap |
| TC109 | internal host failure (a TangoCode bug) |
| TC201 | `show(nope)` |
| TC202 | `define x = 1` then `x = 2` |
| TC203 | `define x = 1` then `define x = 2` |
| TC204 | `show([1] == [1.0])` |
| TC205 | `show(1, 2)` |
| TC206 | `define x = 1\nshow(x())` |
| TC207 | `break` outside a loop |
| TC208 | `if 1 { show(1) }` |
| TC209 | `return 1` outside a function |
| TC210 | `function f() -> Int { "x" }` |
| TC211 | `show(sin(30))` |
| TC212 | `define r = success(1)` |
| TC213 | `match 5 { some(x) => x none => 0 }` |
| TC214 | `match r { success(x) => x }` |
| TC215 | showing or dropping a Result |
| TC216 | `try` outside a Result function |
| TC217 | retired: experimental pack |
| TC218 | retired: modules experimental |
| TC219 | `use "missing.tc"` |
| TC220 | two modules using each other |
| TC221 | retired: text experimental |
| TC222 | two flat modules exporting one name |
| TC223 | `change` at module top level |
| TC224 | `use` after other statements |
| TC225 | over 100 modules / depth 32 |
| TC226 | retired: async experimental |
| TC227 | starting a task twice |
| TC228 | `define a = none` |
| TC229 | showing or dropping an Option |

1.13.0 note (ADR 0042): the driver bundle allow-files bit means the program declares `allow files`; the host live file gate is authoritative per operation and toggles without session restart. Undeclared programs are denied before host file access. Language semantics unchanged.

- 1.17.0 (1 Jan 2027, local, not pushed/tagged, ADR 0046): Jason 1.16.1 — Termux all exact; Emberfall install-over 2s FPS better, stress test requested; saves all passed; Wordfall install-over 2/3s catch/miss/game over, slight FPS drop on catch, saves passed; Orbitfall install-over 3s FPS good, balls out through top line, saves passed; no other issues. Fixes: depth-aware Orbitfall ceiling (py <= 1+222*z/220), shell mash asserts whole circles in arena; visible Stress test button all games (Emberfall 60 sparks+12 goblins, Wordfall 48 letters, Orbitfall 24 spheres); Wordfall flat 64-slot particle ring, no record/append on catch frame. Phase 6: bytecode compile_block/run_block (define/change/assign, if/else, while, final value), examples 25->37 checks; dedupe stale frontend/checker headers corrected, triple-copy dedupe still open. versionCode 11700, CI floor above 11601. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.1 (1 Jan 2027, local, not pushed/tagged): CI #805 loop-limit parity fix. Root cause: ADR 0047 scaled every bootstrap execution to driver caps (loop 100M), so parity reference accepted loops user runtime stops at 1M. Fix: run_source_bootstrap restored to user contract caps (1M loop/256 depth/50M fuel); generated spine frontend/checker tools use explicit scaled entry point; permanent bootstrap_caps_are_user_contract_spine_caps_scaled (loop 1000001 + depth 300 both sides). versionCode 11801, CI floor above 11800. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.2 (1 Jan 2027, local, not pushed/tagged): Windows spine drift CRLF fix. Generated .tc LF-pinned but tools/spine/*.part were not, so Windows CRLF checkout made drift comparison fail on line endings alone. Fix: normalize CRLF to LF both sides in spine_generated_tools_match_parts (lone CR preserved, content drift still fails), .gitattributes tools/spine/*.part text eol=lf, permanent spine_drift_comparison_normalizes_crlf (CRLF equal, content unequal, lone CR). versionCode 11802, CI floor above 11801. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.19.0 (2 Jan 2027, local, not pushed/tagged, ADR 0048): Jason 1.18.2 head 6d4e054 CI #821 green, Termux exact, Emberfall works FPS laggy, Wordfall install-over movement/drop slight FPS drop, Orbitfall stress ok screenshot yellow sphere half above top arena, saves work, startup similar. Fixes: Orbitfall depth-aware physics + draw-time whole-circle clamp inside 8/352/74/406, shell mash asserts tightened; FPS frame dispatch/cache/locals/dirty HUD/scalar zones/burst slots/unrolled Orbitfall, VM frame:33 ratios Emberfall 1.41/1.40/stress3.83x, Wordfall 8.67/8.72/3.22x, Orbitfall 1.41/1.44/2.54x (stress motion tick-driven, phone FPS unverified). Bytecode fuller language subset 98 checks (functions/closures/collections/records/Result/Option/match/try/for/builtins; modules/IO/Angle/Duration/tasks gaps, no type checking, import check 44.6s VM, not production compiler). versionCode 11900, CI floor above 11802. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.19.1 (2 Jan 2027, local, not pushed/tagged): Windows shell identical_frame_is_ack_only_with_fps flake fix. Live-session test asserted on wall-clock FPS value and a title frame repeating exactly under CI load; replaced with deterministic frame_draw_script seam + fixed frame_ms table (0/0.4/16/33/100/1000ms, exact fps text, identical ack-only, changed redraws). No live behaviour change. versionCode 11901, CI floor above 11900. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
