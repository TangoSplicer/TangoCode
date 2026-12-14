# ADR 0009: Experimental feature packs

Status: **accepted** by Jason 14 December 2026, proceed with recommendations: `--experimental <pack>` flag, collections+records first, graduate one at a time. Jason's idea:
bundle syntax+semantics+runtime+CLI work that would usually take
ages into something extraordinary, under an experimental umbrella.
Saved until the calculator proof gate — now reached (v0.7.0).

## Recommendation

Feature packs land behind `--experimental <pack>`:
`tango run --experimental collections app.tc`. Stable language
stays beginner-clean; packs can be bold. Each pack: ADR, tests,
CI on Linux x86-64/ARM64, Windows, Android target, Jason's
Termux run. Graduation removes the flag and bumps the version,
exactly like slices. A disappointing pack is dropped without
breaking promises.

## Pack order (recommendation)

1. **Collections + records together** — lists, maps, `for each`,
   checked indexing, fixed-shape records, property access,
   record patterns in `match`, structured errors. This is where
   TangoCode becomes a real-data language.
2. **Text pack** — interpolation, split/join/trim/contains.
3. **Modules pack** — local modules, visibility, public
   contracts, inference for private functions.
4. **Async pack** — prepare/start/await/when, deterministic
   scheduler first (Work order 3).
5. **Benchmark pack** — harness before any bytecode work.

## Open points

1. Flag form: `--experimental collections` (recommended) or
   in-file `experimental collections` first line?
2. First pack collections+records (recommended) or another?
3. Graduate packs one at a time (recommended) or batch?
