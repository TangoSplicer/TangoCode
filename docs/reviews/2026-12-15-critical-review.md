# Critical review — 15 Dec 2026 (0.29.0)
Probed live, not from memory.

## Works (device+CI proven)
Core language, Decimal exactness, Result/match, collections/records/maps, modules+namespaces,
async/events, closures, files+permission, stdlib in TangoCode, friendly plain-words CLI,
benchmarks, calculator engine, notes app persistence, screen generation, shell compiles Windows.

## Doesn't work / missing (probed)
- No forward references or mutual recursion (TC201) — real programs will hit this.
- No index assignment xs[0]=9 (TC009, poor message) or record update.
- Float display ugly: sin(degrees(30)) = 0.49999999999999994.
- title_case is wrong: "HELLO WORLD" (needs char-level text ops).
- No Option type; empty-list inference thin (first([]) needs match, type unclear).
- Shell: buttons post taps, nothing routes to TangoCode yet; no Android shell/APK;
  Linux shell unproven (needs WebKitGTK); calculator not a working app yet.
- Security: allow files = any path; no sandbox/fuel/memory budget; threat model unwritten.
- Performance: interpreter fib(25) 0.69s Pixel — fine now, games will demand bytecode.
- No package manager, formatter, test runner, debugger, LSP/editor support.
- Reference/guide lag code in places; audit checklist needs refresh.

## Enhance next (priority)
1. Forward refs/mutual recursion. 2. Index assignment + record update, better TC009.
3. Float display rounding. 4. Char-level text + fix title_case.
5. Shell bridge routing + calculator app. 6. Android APK path.
7. Fuel/memory + capability threat model. 8. Formatter/test in TangoCode (self-hosting).

## Persistent interpreter state (Jason, 15 Dec 2026)
Sliced: 1) Session API, state survives taps (0.35.0).
2) Shell holds one session. 3) Stateful calculator display.
4) Hardening: reset, error recovery, memory bounds.
