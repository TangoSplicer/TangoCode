# TangoCode Guide v0.3 (from evidence, 14 Dec 2026)

Supersedes v0.2 planning where built reality differs. ADRs 0002-0016 are the decisions.

## What exists (0.25.0, device-verified, CI Linux/Windows/Android-target)
Language: define/change, functions+closures, if/while/for each, records, lists/maps,
Result/match/try, Decimal exact + Float64 explicit + Angle/Duration, text interpolation,
modules use/public + stdlib namespaces (use stdlib text; text.shout), async prepare/start/
stop/await + when every/after, allow files permission prompt, stdlib in TangoCode.
CLI plain words: new/run/check/try/watch/fix/explain/help/benchmark/build for/version.
Proof apps: scientific calculator engine, notes app with persistence.
Benchmarks (Pixel): fib(25) 0.692s, loop 1M 1.467s, append 10k 0.035s, startup 0.004s.
Zero dependencies. MIT. Tag every successful version.

## Principles (binding)
One language simple->mammoth, no beginner dialect. Four tests: beginner, scale,
security, speed. Plain words, no -- prefixes. Fixes before queued work.
Beginner-friendliness decided by Jason+Muse, no outside/simulated evidence.
Self-hosting: replace in TangoCode as soon as each piece passes same tests.

## Next stages
App UI host (Windows/Linux/Android) -> calculator face -> Android APK ->
2D game proof -> scale/package manager -> compiler in TangoCode -> 3D after 2D good.
Bytecode VM only if benchmarks demand. Option/dynamic/overloads as real code demands.

## Update 15 Dec 2026 (0.42.0)
Forward references, index assignment, friendly floats,
characters/title_case, bridge routing, persistent sessions,
stateful calculator, fuel budget, threat model, path sandbox,
tango format/test, Android spike config (ADR 0018).
