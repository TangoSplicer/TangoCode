# TangoCode Guide v0.3 (from evidence, refreshed 1.16.0 local, 31 Dec 2026; guide v0.4 is Phase 7 work)

Supersedes v0.2 planning where built reality differs. The frozen
rules are `docs/spec/language.md`; decisions are ADRs 0001-0042 (index `docs/decisions/README.md`)
in `docs/decisions/`; the 1.0 cut line is
`docs/roadmap-to-1.0.md`. This guide is the short tour, kept
matching the spec.

## What exists (1.16.0 local ADR 0045; 1.15.1 pushed 81a9c57 CI #763 green Jason-tested 31 Dec; v1.7.1 tagged Latest 40c390f)

Since 1.4.0 user programs are parsed, checked and executed by
TangoCode itself (`tools/runtime.tc`) via a thin Rust host;
no Rust fallback (ADR 0034). 1.4.1 fixed APK responsiveness
(release native library, background worker, coalesced taps);
1.4.2 fixed drag starving frames (Jason-verified 21 Dec).
Phase 5: Emberfall side-scroller (v1.5.1 tagged 1a7af3c) and
reusable game stdlib scenes/entities/tilemap/collision/
sound/save in `stdlib/game.tc` (v1.6.0 tagged Latest
b3bee7a, CI #594 green; Jason Termux game.tc golden +
emberfall-ok, APK opens/works 22 Dec 2026; APK save denied
until shell file consent, ADR 0035). 1.6.1 A1-A4 fix batch
in progress. Stdlib also: physics, json (flat), dates,
random (1.3).

Language: define/change, functions+closures (`Function<...>`
types), if/while/for each, records, lists/maps, Result/Option/
match/try, Decimal exact + Float64 explicit + Angle/Duration,
text interpolation, modules use/public + opt-in namespaces
(`use "helpers.tc" as helpers`, `public define` constants),
stdlib namespaces (`use stdlib text; text.shout(...)`), async
prepare/start/stop/await + when every/after, `allow files`
permission with symlink-safe sandbox, equality by contents for
every value type (map/record order does not matter; functions/
tasks/Unit cannot be compared). Spec complete; comments locked ADR 0027:
`#` taught first, `//` also valid.

CLI plain words: guided menu, new/run/check/try/watch/fix/
explain/help <word>/benchmark/build for/format/test/version.
No `--` prefixes taught; old forms accepted quietly.

Proofs: scientific calculator (engine + face, evaluates in
TangoCode), notes app, Android APK (own Kotlin WebView host,
consistent signing, update-over proven), Breakout 2D (drag,
sound, lives, game-over reset). APK checks are regression proof;
Termux suite + feature probe are feature proof.

Testing: 185 core tests by addition at v1.6.0 + shell
tests in CI (run #594 green incl. coverage gate); deterministic fuzz 6000 cases,
arithmetic property 200, every example golden-tested, error
catalogue 57 codes explainable. Coverage measured 0.110.0:
81.4% lines total, CLI main riskiest at 42.5% before new CLI
branch tests — see `docs/coverage.md`.

Zero core dependencies, MIT. Tag every successful version once
CI-green and Jason device-verified.

## Principles (binding)

One language simple->mammoth, no beginner dialect (ADR 0003).
Four tests: beginner, scale, security, speed. Plain words:
simple, understandable, means what it does; discuss if a word
fits better elsewhere. Fixes before queued work. Hardening,
then another hardening pass = super hardening. No shortcuts;
green CI proves compile, not that an app opens. Beginner-
friendliness decided by Jason+Muse, no outside/simulated
evidence. Self-hosting: replace in TangoCode as soon as each
piece passes the same tests (stdlib first, then tools, then
compiler front end; Rust bootstrap until parity).

## Where it stands / next

Stability phase (ADR 0022): stable language first, testing
woven in, less reliance last. Done: equality, fuzz/examples,
error catalogue, modules minimum, inference decision, stdlib
minimum, security bounds, spec/guide, coverage. Must list complete except the 1.0 release gate itself:
final CI, Jason final APK check, Jason's call, tag.
Done 0.111.0: comment lock, format/test tools in TangoCode,
calculator page generated from screen.tc. Done 0.112.0:
lexer/parser in TangoCode (tools/frontend.tc) at canonical
tokens+AST+error-code parity with Rust on 133 cases incl.
parsing itself; Rust stays bootstrap (ADR 0028). Done
0.113.0: Stage 1 super-hardening — error code+span+message
parity, unicode-whitespace TC001 parity, `\r` escape,
300 soup cases, round-trip proof, speed measured; depth
gap accepted (ADR 0029). Checker/runtime migration after
1.0, Jason's choice.
1.0.0 candidate prepared; not tagged until Jason final APK + call. After 1.0: packages, dynamic objects, user
generics/overloads, native/JIT, 3D after 2D is genuinely good,
CLA before any outside contribution, trademark, licence change.

## History (condensed; detail in CHANGELOG.md)

0.25 plain-words CLI; 0.42 path sandbox; 0.50 masked APK
failure — shortcuts never again; 0.80 `//` comments beside `#`
(unsettled); 0.83 Option; 0.87 formatter/golden/async tests;
0.97 own Android host after breadcrumb panic proof, taps work;
0.98 consistent signing; 0.99-0.100 Breakout; 0.101-0.107
stability slices; 0.108 lives heading fix; 0.109 game-over
reset; 0.110 spec/guide/equality verify/coverage; 0.111 comment lock/tools/shell shrink; 0.112 front end in TangoCode; 0.113 Stage 1 super-hardening.

1.13.0 (25 Dec 2026, local, not pushed/tagged): deep-dive fixes — popup clears on new game both games, consent/delete live file gate no session restart, CI asserts signing fingerprint/package/versionCode and fails with no secrets, runtime prewarm/load cache + startup budget, deep dive inserted into roadmap (deviations/newcomer/3D/Memory Room/action register mapped, nothing dropped). ADR 0042. Jason device test owed after push/CI; v1.7.1 remains tagged Latest. Guide v0.4 (runnable examples/doctests) is Phase 7 roadmap work, not this file yet.

1.13.1 (25 Dec 2026, local, not pushed/tagged): signing-assert fingerprint transcription fix only. 1.13.0 expected 8c9814f2550f2bfe0ccb7f6de37dfeae0a0d8ce5b6a7e83ce1c1e3b8eb8afb50 was wrong after the 8c9814f2 prefix (browser-report transcription); actual consistent cert is 8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c. Both are 64 hex chars, so CI now asserts exactly 64 lowercase hex chars for expected and actual (naming lengths) before comparing, and versionCode floor rises to above 11300 (11301). No language/game change; 1.13.0 deep-dive fixes ride along unverified on device. Jason APK update-over test still owed after push/CI; v1.7.1 remains tagged Latest.

- 1.15.0 (30 Dec 2026, local, not pushed/tagged, ADR 0044): Jason blast-roadmap chunk, all stages: (1) physics joints/springs, continuous swept collision, sleeping bodies, islands in stdlib/physics.tc; (2) Phase 6 stdlib/testing.tc check/expect/report + examples/testing.tc, CLI run/check argument logic in tools/cli.tc run-plan (host carries out plan, malformed = usage), dedupe/bytecode measured note only (frontend 1852 + checker 4112 parity lines beside runtime.tc 10434; no fake compiler); (3) Phase 7 stdlib/gui.tc widgets/layout/events validated + examples/gui.tc, sandbox safe_path/safe_asset_name words, no network; (4) Phase 8 stdlib/assets.tc manifest/hash/version/licence validation + examples/assets.tc (hash is a checksum, not security); (5) 3D stdlib/physics3d.tc Vec3/Mat4, sphere gravity/plane/sphere collision, perspective projection + examples/physics3d.tc, third app Orbitfall (apps/orbitfall/screen.tc, falling/bouncing projected spheres) own shell feature orbitfall + CI third APK tangocode-orbitfall-apk package uk.tangocode.shell.orbitfall label Orbitfall signing assert/versionCode 11500 floor above 11400, startup snapshot shipped (VM start 3.531s source -> 0.821s snapshot; Emberfall/Wordfall snapshots byte-identical). One game per APK, update-over standard unchanged, breadcrumbs keep. Push/CI + Jason device test owed; Memory Room 1.15.0 node owed parent-side (artifact actions unavailable worker); v1.7.1 remains tagged Latest.

- 1.15.1 (31 Dec 2026, pushed 81a9c57, CI #763 green, untagged): Windows snapshot CRLF fix. Jason numbered device results: Termux all ok; Emberfall install-over ok 3s saves slow/automatic wanted FPS good idle slight drop; Wordfall install-over error, one-time uninstall+fresh, panel remained until new game, 3s; Orbitfall works 3s, boundaries adjust, FPS could much improve.
- 1.16.0 (31 Dec 2026, local, not pushed/tagged, ADR 0045): automatic background saves all games, Orbitfall boundaries/save layers, FPS work measured in docs/benchmarks.md, Phase 6 bytecode subset + corpus, Phase 7 GUI tree/keyboard, Phase 8 asset hash/pipeline, 3D boxes/camera, Phase 9 connected plans sandbox-gated no network execution. Push/CI + Jason numbered checks owed.

- 1.17.0 (1 Jan 2027, local, not pushed/tagged, ADR 0046): Jason 1.16.1 — Termux all exact; Emberfall install-over 2s FPS better, stress test requested; saves all passed; Wordfall install-over 2/3s catch/miss/game over, slight FPS drop on catch, saves passed; Orbitfall install-over 3s FPS good, balls out through top line, saves passed; no other issues. Fixes: depth-aware Orbitfall ceiling (py <= 1+222*z/220), shell mash asserts whole circles in arena; visible Stress test button all games (Emberfall 60 sparks+12 goblins, Wordfall 48 letters, Orbitfall 24 spheres); Wordfall flat 64-slot particle ring, no record/append on catch frame. Phase 6: bytecode compile_block/run_block (define/change/assign, if/else, while, final value), examples 25->37 checks; dedupe stale frontend/checker headers corrected, triple-copy dedupe still open. versionCode 11700, CI floor above 11601. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.1 (1 Jan 2027, local, not pushed/tagged): CI #805 loop-limit parity fix. Root cause: ADR 0047 scaled every bootstrap execution to driver caps (loop 100M), so parity reference accepted loops user runtime stops at 1M. Fix: run_source_bootstrap restored to user contract caps (1M loop/256 depth/50M fuel); generated spine frontend/checker tools use explicit scaled entry point; permanent bootstrap_caps_are_user_contract_spine_caps_scaled (loop 1000001 + depth 300 both sides). versionCode 11801, CI floor above 11800. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.2 (1 Jan 2027, local, not pushed/tagged): Windows spine drift CRLF fix. Generated .tc LF-pinned but tools/spine/*.part were not, so Windows CRLF checkout made drift comparison fail on line endings alone. Fix: normalize CRLF to LF both sides in spine_generated_tools_match_parts (lone CR preserved, content drift still fails), .gitattributes tools/spine/*.part text eol=lf, permanent spine_drift_comparison_normalizes_crlf (CRLF equal, content unequal, lone CR). versionCode 11802, CI floor above 11801. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.19.0 (2 Jan 2027, local, not pushed/tagged, ADR 0048): Jason 1.18.2 head 6d4e054 CI #821 green, Termux exact, Emberfall works FPS laggy, Wordfall install-over movement/drop slight FPS drop, Orbitfall stress ok screenshot yellow sphere half above top arena, saves work, startup similar. Fixes: Orbitfall depth-aware physics + draw-time whole-circle clamp inside 8/352/74/406, shell mash asserts tightened; FPS frame dispatch/cache/locals/dirty HUD/scalar zones/burst slots/unrolled Orbitfall, VM frame:33 ratios Emberfall 1.41/1.40/stress3.83x, Wordfall 8.67/8.72/3.22x, Orbitfall 1.41/1.44/2.54x (stress motion tick-driven, phone FPS unverified). Bytecode fuller language subset 98 checks (functions/closures/collections/records/Result/Option/match/try/for/builtins; modules/IO/Angle/Duration/tasks gaps, no type checking, import check 44.6s VM, not production compiler). versionCode 11900, CI floor above 11802. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.19.1 (2 Jan 2027, local, not pushed/tagged): Windows shell identical_frame_is_ack_only_with_fps flake fix. Live-session test asserted on wall-clock FPS value and a title frame repeating exactly under CI load; replaced with deterministic frame_draw_script seam + fixed frame_ms table (0/0.4/16/33/100/1000ms, exact fps text, identical ack-only, changed redraws). No live behaviour change. versionCode 11901, CI floor above 11900. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
