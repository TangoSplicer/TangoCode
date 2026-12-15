# Full critical review — 15 Dec 2026 (halt, Jason instruction)

Rule noted: work must be rechecked; shortcuts must never happen.
Trigger: APK CI job masked failure with `|| echo` — green check, no APK.

## Works (probed)
Core language, Decimal, Result/match, collections/records/maps, modules,
async/events, closures, files+permission+sandbox, stdlib in TangoCode,
plain-words CLI, benchmarks, calculator/notes, screen+bridge+session.
115 tests, ~58 table cases (0.46-0.49).

## Issues found / known
1. APK: no SDK/NDK setup in CI, failure masked, shell is desktop
   wry/tao code — Android entry point unproven. Fix A chosen by Jason:
   proper SDK/NDK CI, no fallback, upload artefact, iterate honestly red.
2. 115 unwrap/expect/panic sites in crates — audit each: user input must
   never panic. Highest-value hardening.
3. Fuel counter thread-local, never reset — long sessions may false-trip.
4. No memory budget; threat model lists it open.
5. Path sandbox substring `..` crude; symlinks untested.
6. if/else as final expression TC210 — beginner trap, decide.
7. Empty-list inference thin in places; Option unbuilt (ADR 0019).
8. Calculator `=` shows expression, not evaluated result; display via
   show, not page re-render. HTML escaping in screen stdlib untested.
9. Async: real threads/sleep, no deterministic scheduler; handler fault
   ends subscription silently.
10. No fuzz/property/golden tests; async/session/module coverage thin.
11. Reference/guide lag risk; docs must be rechecked each slice.
12. Formatter strips indentation (tools/format.tc first-slice quality).

## Priority fixes proposed
1. Remove CI masking everywhere (`|| true`, `|| echo`); honest red.
2. Panic audit + fuzz-ish malformed-input table.
3. APK fix A: SDK platform + NDK, cargo-apk, artefact upload.
4. Fuel reset per run/session; memory budget design.
5. Golden error-message tests; async/session tests.
6. Calculator evaluation + re-render; screen escaping tests.
