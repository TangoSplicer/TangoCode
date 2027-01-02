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

## Frame cost (1.16.0, build VM, release, stripped shell probe, frame:33 = two steps)

| Game | Before (31 Dec baseline) | After 1.16.0 |
|---|---|---|
| Wordfall | 17.85 / 19.95 / 22.50 ms | 16.88 / 19.34 / 20.03 ms |
| Emberfall | 63.60 / 50.61 / 48.38 ms | 61.97 / 47.57 / 46.92 ms |
| Orbitfall | 170.55 / 165.79 / 165.80 ms (first measured) | 66.45 / 68.20 / 66.75 ms |

Page timer also 33ms -> 16ms, so one fixed step per tap on
device instead of two; do not conflate the two effects.
Phone fps unverified until Jason reports the FPS line.
Device starts Jason-reported: 11s/13s at 1.13.1 (30 Dec),
3s all three games at 1.15.1 (31 Dec).

- Jason 1.15.1 device results (31 Dec 2026, head 81a9c57, CI #763 green, three APKs): 1 Termux 1.15.1 all ok (testing FAIL line intentional example, 10 of 10 then broken 1 of 2). 2 Emberfall install-over ok, 3s start, Start/move/jump good, saves slow but works, No saves works, saves should be automatic in background, Game Over panel disappears on new game, FPS good idle, slight drop moving platform/enemy. 3 Wordfall install-over no (error), uninstall + fresh install, saves ok once game over otherwise panel remains until new game, 3s start, FPS could be a tad better, controls/catch ok. 4 Orbitfall all works, 3s start, bounces forward/back, boundaries need adjusting, FPS ok could much improve. Not tagged; v1.7.1 Latest. Save persistence across force-close/reopen not separately confirmed; phone fps numbers not reported.

- 1.16.0 (31 Dec 2026, local, not pushed/tagged, ADR 0045): Jason 1.15.1 numbered results — Termux all ok (testing FAIL intentional); Emberfall install-over ok 3s, saves slow works, should be automatic background, panel disappears, FPS good idle slight drop platform/enemy; Wordfall install-over error, uninstall+fresh done, panel remained until new game unless game over, 3s, FPS tad better; Orbitfall works 3s, boundaries adjust, FPS ok could much improve. Fixes: automatic background saves all three games after consent (debounced pending flush pause/terminal/240 ticks, panel only Scores/Export, clears immediately Start/import/consent/delete); Orbitfall radius-aware depth walls/ceiling/caps/border + full save layers; FPS timer 33->16ms, no thread per tap, in-place draw script, shared Arc text, Orbitfall flat frame path. Frame:33 VM Wordfall 17.85/19.95/22.50 -> 16.88/19.34/20.03, Emberfall 63.60/50.61/48.38 -> 61.97/47.57/46.92, Orbitfall 170.55/165.79/165.80 -> 66.45/68.20/66.75 ms/frame. Phase 6 bytecode.tc measured subset + corpus.tc 48 cases; Phase 7 gui tree/focus/keyboard; Phase 8 assets FNV-1a64 + load pipeline; 3D boxes/camera; Phase 9 connected.tc sandbox-gated plans, no network execution. Example checks +142. versionCode 11600. Push/CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.17.0 (1 Jan 2027, local, not pushed/tagged, ADR 0046): Jason 1.16.1 — Termux all exact; Emberfall install-over 2s FPS better, stress test requested; saves all passed; Wordfall install-over 2/3s catch/miss/game over, slight FPS drop on catch, saves passed; Orbitfall install-over 3s FPS good, balls out through top line, saves passed; no other issues. Fixes: depth-aware Orbitfall ceiling (py <= 1+222*z/220), shell mash asserts whole circles in arena; visible Stress test button all games (Emberfall 60 sparks+12 goblins, Wordfall 48 letters, Orbitfall 24 spheres); Wordfall flat 64-slot particle ring, no record/append on catch frame. Phase 6: bytecode compile_block/run_block (define/change/assign, if/else, while, final value), examples 25->37 checks; dedupe stale frontend/checker headers corrected, triple-copy dedupe still open. versionCode 11700, CI floor above 11601. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.1 (1 Jan 2027, local, not pushed/tagged): CI #805 loop-limit parity fix. Root cause: ADR 0047 scaled every bootstrap execution to driver caps (loop 100M), so parity reference accepted loops user runtime stops at 1M. Fix: run_source_bootstrap restored to user contract caps (1M loop/256 depth/50M fuel); generated spine frontend/checker tools use explicit scaled entry point; permanent bootstrap_caps_are_user_contract_spine_caps_scaled (loop 1000001 + depth 300 both sides). versionCode 11801, CI floor above 11800. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.2 (1 Jan 2027, local, not pushed/tagged): Windows spine drift CRLF fix. Generated .tc LF-pinned but tools/spine/*.part were not, so Windows CRLF checkout made drift comparison fail on line endings alone. Fix: normalize CRLF to LF both sides in spine_generated_tools_match_parts (lone CR preserved, content drift still fails), .gitattributes tools/spine/*.part text eol=lf, permanent spine_drift_comparison_normalizes_crlf (CRLF equal, content unequal, lone CR). versionCode 11802, CI floor above 11801. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.19.0 (2 Jan 2027, local, not pushed/tagged, ADR 0048): Jason 1.18.2 head 6d4e054 CI #821 green, Termux exact, Emberfall works FPS laggy, Wordfall install-over movement/drop slight FPS drop, Orbitfall stress ok screenshot yellow sphere half above top arena, saves work, startup similar. Fixes: Orbitfall depth-aware physics + draw-time whole-circle clamp inside 8/352/74/406, shell mash asserts tightened; FPS frame dispatch/cache/locals/dirty HUD/scalar zones/burst slots/unrolled Orbitfall, VM frame:33 ratios Emberfall 1.41/1.40/stress3.83x, Wordfall 8.67/8.72/3.22x, Orbitfall 1.41/1.44/2.54x (stress motion tick-driven, phone FPS unverified). Bytecode fuller language subset 98 checks (functions/closures/collections/records/Result/Option/match/try/for/builtins; modules/IO/Angle/Duration/tasks gaps, no type checking, import check 44.6s VM, not production compiler). versionCode 11900, CI floor above 11802. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.19.1 (2 Jan 2027, local, not pushed/tagged): Windows shell identical_frame_is_ack_only_with_fps flake fix. Live-session test asserted on wall-clock FPS value and a title frame repeating exactly under CI load; replaced with deterministic frame_draw_script seam + fixed frame_ms table (0/0.4/16/33/100/1000ms, exact fps text, identical ack-only, changed redraws). No live behaviour change. versionCode 11901, CI floor above 11900. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
