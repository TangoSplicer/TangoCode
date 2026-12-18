# Guide v0.2 implementation audit (2026-12-14)

## Implemented, device-verified
- [x] Core: define/change, functions, if/else, while, for each, blocks, word logic
- [x] Numerics: checked Int, exact Decimal, explicit Float64, Angle, Duration
- [x] Result/match/try; records; lists; maps; text + interpolation
- [x] Modules: use/public, cycles, limits, no silent re-export
- [x] Async tasks: prepare/start/stop/await/wait
- [x] Scientific calculator engine in TangoCode (proof gate 1)
- [x] Friendly CLI slice (ADR 0014); experimental packs + graduation
- [x] Windows/Linux/Android CI targets; MIT; zero dependencies

## Not yet
- [x] when events/subscriptions (0.20.0)
- [x] Closures + filter/map (0.20.0); mutual recursion, private-function inference still open
- [ ] Dynamic objects, Option, advanced generics
- [ ] Benchmarks, bytecode VM, native compilation
- [ ] UI host, Android packaging, proof apps 2-4 (real app, 2D game, large multi-module)
- [ ] Package manager/registry; capabilities sandbox + threat model
- [ ] Collector decision (GC vs refcount); fuel/memory budgets
- [ ] Hot reload; AI assistant; self-hosting (ADR 0013)
- [ ] Guide v0.3 from evidence
- [ ] CLI later list: format/test/build --for/profile/debug/add/share/upgrade/permissions/learn/doctor

## Update 18 Dec 2026 (0.97.0 tagged)
- [x] Option some/none (0.83.0); benchmarks (0.23.0); UI host + Android APK
  own Kotlin host (ADR 0020), calculator opens/taps/works device-verified
- [x] Threat model, fuel reset, memory guard, path sandbox
- [x] Guide v0.3; tango format/test
- [ ] Signing secrets (Jason keystore), 2D game, package manager,
  dynamic objects, collector decision, bytecode (if measured), 3D
