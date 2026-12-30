# Benchmarks

Release build, median-style single runs, 2026-12-14.
Pixel 8 / Termux numbers are the ones that count.

| Program | Build VM x86-64 | Pixel 8 / Termux |
|---|---|---|
| fib(25) | 0.46s | 0.692s |
| loop 1,000,000 | 1.13s | 1.467s |
| text 20,000 | 0.05s | 0.090s |
| append 10,000 | 0.012s (was 2.20s before fix) | 0.035s |
| startup hello | 0.004s | 0.004s |

Append fix: lists are shared (Arc) with copy-on-write, and
`items = append(items, x)` grows in place when unshared; aliases
still never change. Run: `tango benchmark`.

## Physics and frame budget (1.8.0, build VM, release)

Jason reported low fps in Emberfall, so 1.8.0 measured
before claiming anything. Frame budget at 60fps is
16.7ms; these are VM numbers, phone fps is unverified.

| Workload | Measured |
|---|---|
| `use stdlib game` import + show(1) | 5.6s (module parse/check in the TangoCode runtime) |
| `use stdlib physics` import + show(1) | 9.9s |
| benchmarks/physics.tc: 8 bodies, 60 fixed steps | 17.7s total, ~9.4s stepping (~157ms/step) |
| Same, 1 body, 60 steps | ~3.1s stepping (~52ms/step) |
| Emberfall fixed-step test (~720 frames + startup) | 71.9s at 1.7.1; 91-93s with the 1.8.0 level; 81-83s after Map-indexing global/function lookup in tools/runtime.tc |

Honest reading: Float64 multi-body physics is
simulation/replay grade on this meta-circular
interpreter, not a 60fps phone frame path yet. The
whole-pixel Int words in stdlib/game.tc are the frame
path (Emberfall hill/lift/checkpoint are x-range
guarded), and the Phase 6 bytecode work is the speed
gate for heavier physics. A spatial-hash broad-phase
over Map values was measured far slower than
sweep-and-prune here (map copies on insert), so the
sweep is what shipped.

## Frame cost (1.11.0, build VM, release, stripped shell probe)

Shell frame-cost probe: 120 frame:33 taps per segment
(the shell timer; two fixed steps + draw), tap_script
end to end. Emberfall segment 3 is past the banner
(draw-only), the first two are running/platform area.

| Game | Before 1.11.0 | After 1.11.0 |
|---|---|---|
| Wordfall | 76 / 126 / 132 ms per frame | 22 / 26 / 26 ms per frame |
| Emberfall | 436 / 403 / 388 ms per frame | 95 / 91 / 74 ms per frame |

Phone fps is still unverified; both APKs now show a
host-measured "Game frame Nms - about M fps" line so
Jason can read the device number directly.

## Frame cost (1.12.0, build VM, release, stripped shell probe)

| Game | Before 1.12.0 | After 1.12.0 |
|---|---|---|
| Wordfall | 21.3 / 25.4 / 27.9 ms per frame | 16.9 / 19.3 / 20.0 ms per frame |
| Emberfall | 96.4 / 91.0 / 74.6 ms per frame | 62.3 / 50.0 / 47.6 ms per frame |

Word-complete frame after: 161-163ms (median frame 16.3-16.6ms).
Emberfall won/save frame after: 207-247ms (median ~47-49ms).
Baseline save-frame absolutes were CPU-contended; within-run
ratios are the evidence. Phone fps unverified.

## Startup budget (1.13.0, build VM, release)

| Path | Measured |
|---|---|
| Session start round 0 (runtime.tc parse+check) | 0.071s |
| Session start cached rounds 1-2 | 0.010s |
| `tango check apps/wordfall/screen.tc` (process) | ~7.5-7.6s |
| `tango check apps/emberfall/screen.tc` (process) | ~7.9s |

Budget: consent/delete pay no second load (live gate);
prewarm overlaps runtime parse with loading page. Game
lex/parse/check meta cost dominates and remains Phase 6
snapshot/bytecode work. Phone load time unverified until
Jason reports; do not claim fast load.

- 1.14.0 (30 Dec 2026, local, not pushed/tagged): Jason 1.13.1 — Wordfall will not update over, Emberfall ok; Wordfall start 11s, Emberfall 13s; both saves allowed/not banner visible, no save crash reported (recorded verified as reported; popup/persistence not separately confirmed). Update-over standardised in docs/update-over.md (package per game, one cert fingerprint, versionCode major*10000+minor*100+patch strictly rising, CI asserts all three, one-time uninstall if installed cert differs, export code first). Startup snapshot ADR 0043: checked AST snapshots shipped for both games, shell starts from snapshot skipping lex/parse/check; VM session start Wordfall 8.486s -> 1.583s, Emberfall 9.085s -> 1.955s; Kotlin nativeStart before WebView setup. Snapshot equality + malformed-table tests permanent. Phone start/update-over unverified; v1.7.1 remains tagged Latest.

- 1.15.0 (30 Dec 2026, local, not pushed/tagged, ADR 0044): Jason blast-roadmap chunk, all stages: (1) physics joints/springs, continuous swept collision, sleeping bodies, islands in stdlib/physics.tc; (2) Phase 6 stdlib/testing.tc check/expect/report + examples/testing.tc, CLI run/check argument logic in tools/cli.tc run-plan (host carries out plan, malformed = usage), dedupe/bytecode measured note only (frontend 1852 + checker 4112 parity lines beside runtime.tc 10434; no fake compiler); (3) Phase 7 stdlib/gui.tc widgets/layout/events validated + examples/gui.tc, sandbox safe_path/safe_asset_name words, no network; (4) Phase 8 stdlib/assets.tc manifest/hash/version/licence validation + examples/assets.tc (hash is a checksum, not security); (5) 3D stdlib/physics3d.tc Vec3/Mat4, sphere gravity/plane/sphere collision, perspective projection + examples/physics3d.tc, third app Orbitfall (apps/orbitfall/screen.tc, falling/bouncing projected spheres) own shell feature orbitfall + CI third APK tangocode-orbitfall-apk package uk.tangocode.shell.orbitfall label Orbitfall signing assert/versionCode 11500 floor above 11400, startup snapshot shipped (VM start 3.531s source -> 0.821s snapshot; Emberfall/Wordfall snapshots byte-identical). One game per APK, update-over standard unchanged, breadcrumbs keep. Push/CI + Jason device test owed; Memory Room 1.15.0 node owed parent-side (artifact actions unavailable worker); v1.7.1 remains tagged Latest.
