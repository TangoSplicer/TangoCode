# Changelog

## 1.15.0 — blast roadmap: physics, testing, GUI, assets, 3D Orbitfall (local, not pushed/tagged)

- 1.15.0 (30 Dec 2026, local, not pushed/tagged, ADR 0044): Jason blast-roadmap chunk, all stages: (1) physics joints/springs, continuous swept collision, sleeping bodies, islands in stdlib/physics.tc; (2) Phase 6 stdlib/testing.tc check/expect/report + examples/testing.tc, CLI run/check argument logic in tools/cli.tc run-plan (host carries out plan, malformed = usage), dedupe/bytecode measured note only (frontend 1852 + checker 4112 parity lines beside runtime.tc 10434; no fake compiler); (3) Phase 7 stdlib/gui.tc widgets/layout/events validated + examples/gui.tc, sandbox safe_path/safe_asset_name words, no network; (4) Phase 8 stdlib/assets.tc manifest/hash/version/licence validation + examples/assets.tc (hash is a checksum, not security); (5) 3D stdlib/physics3d.tc Vec3/Mat4, sphere gravity/plane/sphere collision, perspective projection + examples/physics3d.tc, third app Orbitfall (apps/orbitfall/screen.tc, falling/bouncing projected spheres) own shell feature orbitfall + CI third APK tangocode-orbitfall-apk package uk.tangocode.shell.orbitfall label Orbitfall signing assert/versionCode 11500 floor above 11400, startup snapshot shipped (VM start 3.531s source -> 0.821s snapshot; Emberfall/Wordfall snapshots byte-identical). One game per APK, update-over standard unchanged, breadcrumbs keep. Push/CI + Jason device test owed; Memory Room 1.15.0 node owed parent-side (artifact actions unavailable worker); v1.7.1 remains tagged Latest.

## 1.14.0 — update-over standard + startup snapshot (local, not pushed/tagged)

- 1.14.0 (30 Dec 2026, local, not pushed/tagged): Jason 1.13.1 — Wordfall will not update over, Emberfall ok; Wordfall start 11s, Emberfall 13s; both saves allowed/not banner visible, no save crash reported (recorded verified as reported; popup/persistence not separately confirmed). Update-over standardised in docs/update-over.md (package per game, one cert fingerprint, versionCode major*10000+minor*100+patch strictly rising, CI asserts all three, one-time uninstall if installed cert differs, export code first). Startup snapshot ADR 0043: checked AST snapshots shipped for both games, shell starts from snapshot skipping lex/parse/check; VM session start Wordfall 8.486s -> 1.583s, Emberfall 9.085s -> 1.955s; Kotlin nativeStart before WebView setup. Snapshot equality + malformed-table tests permanent. Phone start/update-over unverified; v1.7.1 remains tagged Latest.

## 1.13.1 — signing fingerprint transcription fix (pushed bf85bd1, CI #731 green, Jason tested 30 Dec, untagged)

- 1.13.1 (25 Dec 2026, local, not pushed/tagged): signing-assert fingerprint transcription fix only. 1.13.0 expected 8c9814f2550f2bfe0ccb7f6de37dfeae0a0d8ce5b6a7e83ce1c1e3b8eb8afb50 was wrong after the 8c9814f2 prefix (browser-report transcription); actual consistent cert is 8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c. Both are 64 hex chars, so CI now asserts exactly 64 lowercase hex chars for expected and actual (naming lengths) before comparing, and versionCode floor rises to above 11300 (11301). No language/game change; 1.13.0 deep-dive fixes ride along unverified on device. Jason APK update-over test still owed after push/CI; v1.7.1 remains tagged Latest.

## 1.13.0 — deep-dive fixes: popup, live consent gate, signing assert, load cache (signing assert failed: fingerprint transcription; superseded by 1.13.1, untagged)

- 1.13.0 (25 Dec 2026, local, not pushed/tagged): deep-dive fixes — popup clears on new game both games, consent/delete live file gate no session restart, CI asserts signing fingerprint/package/versionCode and fails with no secrets, runtime prewarm/load cache + startup budget, deep dive inserted into roadmap (deviations/newcomer/3D/Memory Room/action register mapped, nothing dropped). ADR 0042. Jason device test owed after push/CI; v1.7.1 remains tagged Latest.

## 1.12.0 — input coalescing, save speed, frame speed (pushed acb5cb3, CI #712 green, Jason tested 25 Dec, untagged)

- 1.12.0 (24 Dec 2026, local, not pushed/tagged): Jason 1.11.1 screenshots/report — Wordfall loading page said Emberfall, letter speed good, repeated taps one direction slowed input, full correct word caused slowing, Game Over works (score 69, saves off), Emberfall save still crashes, FPS to improve way further. Fixes: loading/error label per game from CI tangoLabel via BuildConfig; input coalesced/bounded in page JS and Kotlin (duplicate down/up dropped, opposite cancels, cap 8, protected start/pause/consent/delete, frames rotate not starve, movement taps no breadcrumb sync I/O); save checksum single-parse/host split (same checksum values, old saves verify), word-complete saves only when best changed, huge-best import overflow fixed, restart failure falls back to playable file-denied session, staged save/consent breadcrumbs (kind only). Frame frame:33 VM Wordfall 21.3/25.4/27.9 -> 16.9/19.3/20.0ms, Emberfall 96.4/91.0/74.6 -> 62.3/50.0/47.6ms; word-complete ~161-163ms, Emberfall won frame 207-247ms (baseline contended, ratios evidence). Emberfall save crash not reproduced locally; hypothesis seconds-scale save freeze/watchdog or consent-restart peak, device root cause unverified — breadcrumb/status is evidence if recurs. ADR 0041.

## 1.11.1 — CI #696 Windows shell test fix (pushed 37c3c69, CI #700 green, Jason tested, untagged)

- CI #696 red only Windows shell test tap_script_runs_on_big_stack_and_reports: 1.11.0 raised tap-label cap 64->128 chars for import codes, test still asserted 65-char label ignored (Windows job is where shell tests run; other jobs green, APKs built, per parent report). Not a Windows path difference — stale assertion. Fixed test boundary table: empty ignored, 65 and 128 reach program, 129 ignored. Version 1.11.1.

## 1.11.0 — Wordfall miss fix, save-store layers, frame speed (pushed, CI #696 red Windows shell test only; superseded by 1.11.1 fix)

- Jason 24 Dec 2026: Wordfall 1.10.2 works, speed better, but a letter reaching the bottom without a catch crashes. Two root causes reproduced and fixed: (1) a final if/else gave Unit at runtime (checker accepted it) in both runtimes — Wordfall's needed letter became `()`; else-if chains now check and run as the function result. (2) The lives bar `lives * 100 / 3` is Decimal (66.66...), so after the first miss the whole draw line failed shell validation and the canvas froze. Table tests: miss x3 to game over with decoy dodged between, wrong catch, tail-if named/else-if/closure.
- 1.10.2 verified: CI #683 head 2a82d00, Jason works/speed better (supersedes local/not-pushed claims).
- Save-store layers visible in both games (ADR 0040): sound setting, top-5 high scores, profile name, export/import code text (mirrored into the page input), delete-my-data two-tap shell flow; reusable `SaveData` words in stdlib/game.tc, consent-gated failure values, own folder per game, legacy saves upgrade.
- Frame speed measured (shell frame-cost probe, frame:33, release VM): Wordfall 76-132 -> 22-26 ms/frame, Emberfall 388-436 -> 74-95 ms/frame. Cached word/HUD/panel/background, inlined frame path, bucketed global/function lookup (the Map index was a linear scan in the meta runtime), small-int interning, fast name hashing, shell draw-diff, host-measured FPS line on the page. Phone fps unverified until device test.
- Jason decisions 24 Dec: breadcrumbs keep permanently (open closed); Memory Room phone overlap fixed, Jason verified (open closed).

## 1.10.2 — Wordfall slower letters (pushed 2a82d00, CI #683 green, Jason tested, untagged)

- 1.10.2 (24 Dec 2026, Jason: letters drop too fast): sub-pixel fall, first word ~4.1s to fall (was ~0.9s), cap rises per completed word to ~2.45s, HUD Speed 1-6 visible. 1.10.1 verified: Jason second pull reached a3b5736, tango 1.10.1, wordfall-ok (earlier pull predated push landing in his clone view; discrepancy resolved).

## 1.10.1 — One game per APK (a3b5736, Jason pull verified tango 1.10.1/wordfall-ok; CI #676 browser-reported)

- Jason device: clicking Wordfall switch crashed APK.
  Approved fix: no in-app switch. CI builds two APK
  artifacts (tangocode-emberfall-apk, tangocode-wordfall-apk),
  each single bundled game via Cargo feature, distinct app
  label/package suffix/save folder, install side by side.
- Wordfall no longer imports full stdlib engine for five
  draw calls (local menu/HUD/dialog); stale game: taps
  refused, session kept; restart retry removed.

## 1.10.0 — Wordfall visible second genre (local, not pushed/tagged)

- New bundled word game `apps/wordfall/screen.tc`, visible
  in the APK beside Emberfall via shell switch buttons
  (Emberfall / Wordfall); each game own save folder/consent.
  Falling letters, basket catch, spell target words, decoys,
  lives/score/best, pause, particles, sound; engine menu/
  HUD/dialog words integrated visibly (ADR 0039).
- Standing rule from Jason 1.9.0 feedback: slices visible/
  testable in bundled game/APK or explicitly say why not.

## 1.9.0 — Reusable game engine (pushed 6518b47, CI #658 green, Jason verified, untagged)

- New opt-in `stdlib/engine.tc` (all TangoCode, over
  stdlib game; ADR 0038): shape-sprite sheets, frame
  animation (loop/one-shot/ping-pong), flip and tint;
  camera follow-smoothing/zoom/shake and fade/wipe
  transitions; scene stack; menus/HUD/dialogs with
  draw-separator-cleaned text; music tone loops with
  volume/mute persisted via the save store (graded shell
  gain not claimed); remappable bindings, swipe, pinch,
  gamepad-absent as a failure value; tilemap levels from
  text with spawns/checkpoints/respawn; entity-component-
  lite World/Actor; breadth-first pathfinding; seeded
  procedural levels (corridor-carved, always solvable)
  and scatter; dialogue/quest checked data; accessibility
  settings persisted via the save store, reduced motion,
  subtitles, colour-blind palette checker; performance
  overlay arithmetic; deterministic input replay with
  text round-trip and checksum.
- Separate module on purpose: Emberfall does not import
  it, so its startup, frame loop and save path are
  unchanged (deferred Allow-saves crash/speed not
  worsened, not fixed here). No shell/Android change.
- Proof: examples/engine.tc golden + game_engine_table
  (failures/caps/cleaning/denied-save, 12 seeded levels
  solvable with contiguous paths). Core +1 test.

## 1.8.0 — Physics super-enhancement (pushed 8b99b91, CI #649 green, Jason tested, untagged per Jason)

- `stdlib/physics.tc` (Float64, all TangoCode): unit types
  Length/Mass/Speed/Acceleration/Force/Energy with plain
  constructors and no silent mixing (ADR 0037), materials
  (friction/restitution combined on contact), slopes
  (height/gradient/normal/slide/rest), raycasts (rect,
  segment/slope, nearest rects/circles), triggers,
  moving platforms (position a pure function of tick,
  rider carry), rigid disc bodies (force/torque, impulse
  spin, momentum/energy, disc collision with clamped
  friction, settling floor contact), sweep-and-prune
  broad-phase, deterministic world step + replay checksum.
- `stdlib/game.tc` whole-pixel versions for the frame
  loop: slope top/draw, moving platform, triggers, pixel
  ray box, slide/bounce, broad-phase pairs, state
  checksum. Emberfall level gains a slope hill, a
  patrolling platform and a one-shot checkpoint trigger,
  each consulted only near its x range.
- Frame budget measured (docs/benchmarks.md): global and
  function lookup in tools/runtime.tc are now Map-indexed
  (linear scans taxed every later global); Emberfall
  fixed-step VM test 71.9s baseline, 91-93s with the new
  level before the index, 81-83s after. Phone fps still
  unverified; Float64 multi-body steps are simulation
  grade on this interpreter, Int game words are the
  frame path.
- Permanent tests: physics table (58 lines), seeded
  broad-phase/replay/conservation property, game table
  (35 lines), Emberfall slope/platform/trigger session.
  Core 195 by addition. Examples: physics.tc new,
  game.tc extended. ADR 0037.

## 1.7.1 — Allow-saves crash + speed fix

- Consent restart drops old session before starting fresh (two meta-circular heaps peaked together on Android, 1.7.0 device crash); input quiesced across consent, consent taps deduped, consent breadcrumbs, Kotlin passes filesDir.
- Particles step/draw skipped when none live.
- Windows: save root/breadcrumb fall back to USERPROFILE
  (Windows sets no HOME); shell formatting fixed (CI #632).

## 1.7.0 — Shell save store + particles (local, not pushed/tagged)
- Reusable save store for all future games: app-private
  root, per-game isolation, remembered/revocable consent
  (Allow saves / No saves, applies immediately via session
  restart), 1 MiB per-game quota, denied = failure value.
- Save format v2 in stdlib/game.tc: slots 1..8, version +
  checksum, v1 upgrade read, .bak corruption fallback.
  Emberfall best+score persist in slot 1 (APK proof owed).
- Particles in stdlib/game.tc: burst/step/add/draw, capped,
  deterministic; Emberfall bursts on gem/hurt/win.
- ADR 0036. Permanent tests: particles/slots/checksum/
  backup/denied in runtime; consent/root/isolation/quota
  in shell (probe-verified, GTK absent locally).

## 1.6.2 — Emberfall multi-touch + goblin head (local, not pushed/tagged)
- Jason device report on 1.6.1 (CI #608 green, head
  e6833df, Termux + APK/buttons verified, score 30 lives 1):
  hold Right then tap Jump did nothing; waiting ~1s then
  Jump worked. Cause: a quick tap's down+up can both process
  between frames, so a held-only jump check never sees it.
  Fix: jump press latched 12 steps in Emberfall, consumed on
  next grounded step. Page input is now per-pointer:
  setPointerCapture + pointerId tracking per button and for
  canvas drag, matching-pointer up/cancel only, no
  pointerleave release, Start/Pause on pointerdown not
  click (click can be suppressed during multi-touch).
- Goblin head vanished against green hills (green-on-green):
  black outline + eyes added to the goblin sprite.
- Permanent tests: buffered jump held-left/right/drag,
  goblin head every animation frame, page multi-touch
  assertions; Node simulation of the page script with
  simultaneous pointers.

## 1.6.1 — A1-A4 fix batch (pushed e6833df, CI #608 green, Jason verified; not tagged)
- CI #603 Android APK failure (head 692da86, all other jobs
  green, signing consistent): pushed workflow called Gradle
  release task, exit 2. Local ci.yml already said
  assembleDebug — pushed/local drift, exact release-task
  failure line unverified without log. Fix: shipped route
  reaffirmed assembleDebug + release .so (proven), workflow
  guard fails if release task reappears, release build type
  signing kept but documented untested/not shipped, stale
  shell/android/README (WryActivity/calculator) rewritten.
- A1 records: CURRENT-STATE/reference/REVIEW-PROTOCOL,
  README, roadmap register/Phase 5 status, ADR 0030/0031/
  0033 accepted/verified, new ADR 0035 (Phase 5 game stdlib;
  APK save denied until shell consent), guide/spec brought
  to v1.6.0 / 185 core at v1.6.0.
- A2 CI security: android-apk/signing job no longer runs
  on pull_request, passwords removed from GITHUB_ENV,
  permissions contents:read, persist-credentials false.
- A3 supply chain: actions pinned to SHAs, Rust 1.100.1
  pinned, --locked on cargo build/test/check/clippy,
  cargo-apk 0.10.0, Gradle 8.7 bin distribution checksum
  asserted in CI.
- A4 aggregate heap: every store charged (runtime.tc +
  Rust mirror); many-small-values bypass reproduced
  (450x655360 bytes, exit 0) then fixed to TC108.
  3 new tests, 118 assertions. Core 188 by addition.

## 1.6.0 — Reusable game stdlib (Phase 5 slice 2)
- `stdlib/game.tc` grows from draw words into reusable game
  words any genre can use: scenes (title/playing/paused/won/
  over as names + tick), entities (move/patrol/hurt/heal/
  draw), tilemaps (text rows, solid/colour/draw visible
  only), collision boxes (overlaps/contains/clamp/one-way
  landing), fixed-step plan and held-input direction, sound
  (note/tune/sound_effect) and save games (key=value text,
  save_game/load_game through the `allow files` sandbox;
  denied host is a failure value, never a crash).
- Emberfall rebuilt on those words: scene state, goblin and
  gems as entities, platforms as collision boxes, ground as
  a tilemap, named sound effects, best-score save (ignored
  where the shell host denies files — shell save consent is
  still owed, so APK save is not claimed).
- Shell spaces tone sequences out (90ms apart) instead of
  playing every beep at once; frequencies still validated.
- New `examples/game.tc` proves the words without a canvas.

## 1.5.1 — Emberfall responsiveness/layout (Jason device report 21 Dec)
- Input taps (down:/up:/drag) set state only, no full redraw;
  draw commands inlined instead of game.* calls per command.
- Frame timer 16ms -> 33ms (30fps draw, fixed 16ms sim steps
  unchanged); buttons queue in page and win the ack over
  frame/drag; Kotlin drops stale coalesced work on a button.
- Layout: full-width canvas, Start/Pause row, Left/Right pad
  bottom-left, big Jump bottom-right. Loading page now says
  "Loading Emberfall..." (expected while session starts).

## 1.5.0 — Phase 5 slice 1: Emberfall side-scroller
- New bundled fantasy side-scroller `apps/emberfall/screen.tc`
  (knight, gems, goblin, banner goal; Breakout retained as
  regression source/tests). Fixed 16ms timestep with elapsed-ms
  accumulator, 100ms clamp, max five steps and excess dropped.
- Held input: Left/Jump/Right buttons, keyboard arrows/space/P,
  canvas drag steering; down:/up: labels, legacy frame = 16ms.
- stdlib game camera_x/screen_x and sprite words
  (knight/goblin/tree/gem/banner, frame animation), all through
  the existing validated draw commands; parallax hills, camera
  clamped to the 1600px world.
- Shell/Kotlin frame coalescing now accumulates elapsed ms
  (capped 100) and still wins over drag; CI APK content check
  follows the bundled game (Emberfall).

## 1.4.2 — Drag no longer stops the ball (Jason device report 21 Dec)

- 1.4.1 coalescing starved frames: while dragging, every ack
  immediately sent the pending drag, so the 50ms frame timer
  always found the page busy and dropped its frame; the ball
  stopped until the drag ended. Frames are now remembered
  (pendingFrame) and win the ack in the page, and Kotlin drains
  frame before drag, keeping the unchosen drag pending — frame
  and drag alternate, so the ball keeps moving while dragging.
- APK size: 1.4.1 artefact 3.47 MB vs 1.4.0 7.12 MB. Expected:
  1.4.0 shipped a debug native library (unoptimised, debug
  info); 1.4.1 ships the release library (optimised, no debug
  info). Nothing was removed from the app.

- Coverage gate: tango-syntax floors met by 3 new table tests
  (diagnostic/op/type/span units, 24 valid constructs, 60+ error
  branches incl. deep not/call bounds), floors not lowered.
  Syntax alone measures 96.4% lines / 95.0% regions locally.

## 1.4.1 — APK responsiveness fix (Jason device report 21 Dec)
- Root cause batch: CI shipped a DEBUG native library (`cargo apk build` without `--release`, debug .so copied into the APK); harmless when Rust ran programs, seconds-per-tap once 1.4.0 made taps meta-circular. CI now builds/copies the release .so, with guards.
- cargo-apk `--release` demands a release signing key even though its APK is discarded (only the .so is copied into the Gradle APK). CI generates a throwaway runner keystore for cargo-apk (`CARGO_APK_RELEASE_KEYSTORE`/`_PASSWORD`); the shipped APK is still signed by Gradle with the TANGO_* secrets, or the loud ephemeral-debug fallback when none are set, partial secrets still fail. Jason's real keystore is deliberately not handed to cargo-apk (it only accepts a store password, no alias/key password).
- Android host: nativeStart/nativeTap no longer run on the UI thread (that froze load/buttons/drag and ANR-crashed). Loading page shows instantly, session work runs on one background thread, only evaluateJavascript returns to UI.
- Frame/drag coalescing both sides: page gates frame/drag on tap acknowledgement (latest drag kept), Kotlin coalesces latest-only while busy; buttons always run. No unbounded 50ms frame queue behind a slow tap.
- No breadcrumb file append+sync_all for frame/drag taps.
- Session watchdog unchanged (30s start / 10s tap inactivity, poison+reset); it now bounds a background tap instead of a frozen UI.

## 1.4.0 — Complete switch-over (Phase 4; old Phase 4 onwards shifted later)
- User programs are now parsed, checked and executed by TangoCode itself: tools/runtime.tc (lexer/parser/checker/interpreter, 9,960 lines) runs every program through the thin Rust host driver (crates/tango-runtime/src/driver.rs, ADR 0034). No Rust fallback runs a user program; Rust is bootstrap/host only (process, filesystem, sandbox/consent, module supply, timers/threads, shell/JNI).
- Runtime completeness: modules with privacy/namespaces/diamond/per-file attribution, Float64/Angle/Duration + maths, host ask/files, async prepare/start/stop/await + when, session taps. No TC109 unsupported paths; interpreted caps match Rust-era limits, host limits scaled for the embedded runtime.
- CLI run/check/try/watch/fix/test/benchmark/menu and shell Session (calculator/Breakout) switched; structured diagnostics with file/caret/hint and exit codes; module-diagnostic render panic fixed.
- Coverage gate: runtime lib.rs floors met by 3 new branch tests (Decimal/Value/Host, bootstrap interpreter, sandbox/files/async), floors not lowered; Decimal i128::MIN abs-overflow panic fixed.
- Honest cost: meta-circular speed (everyday check ~4.7s release VM; Breakout frame far above 50ms budget), real-mode async cooperative, session watchdog with reset recovery. Test builds optimised ([profile.test] opt-level 2) because the suite is now meta-circular.

## 1.3.0 — Phase 3 everyday completeness
- New stdlib in TangoCode: physics (Vec2/projectile/collision/ray), json (flat objects, honest scope), dates (civil calendar), random (seeded deterministic). Example examples/everyday.tc CI-run.
- Scale proof apps/scale (9 files, 478 lines, diamond namespaces); packages not demanded, private-function inference re-deferred, ADR 0033.
- Diagnostics: module parse errors attributed to the module file (was innocent main line); every CLI error hints `tango explain <code>`. First-error-only stays.

## 1.2.0 — Phase 2 runtime/memory/CLI/shell
- Runtime in TangoCode (tools/runtime.tc) parity vs Rust on 72 table cases; excluded Float64/Angle/Duration/async/modules/host IO clean TC109, lower caps named. Rust runtime still runs programs.
- Memory ADR 0032: host Arc refcounting, no tracing GC; 256MiB aggregate live-heap budget TC108 wired at large bindings/append, exact deep check near limit.
- CLI wording/suggestions in tools/cli.tc; shell breadcrumb keeps stage+panic, glue audit docs/reviews/2026-12-20-shell-glue-audit.md (keep recommendation, Jason decision).
- Fixed checker/runtime Function-parameter spec split (`->` depth) found by runtime work.

## 1.1.0 — Phase 1 self-hosting spine
- Checker in TangoCode (tools/checker.tc) parity 339 cases code+span+message; single-file semantics, Rust checker still runs. ADR 0031.
- Iterative frontend depth to Rust 127 parens/prefix/calls; blocks 100, List 127, clean TC006 beyond.
- Speed: release self-parse 2.106s to 0.825s median VM; deterministic async scheduler exact tests; coverage gate 90.0% lines / 88.45% regions.

## 1.0.0 — candidate (not tagged; Jason final APK + call owed)
- 1.0 gate audit (ADR 0030): every roadmap Must item checked against evidence; shell/Android rule ticked with Jason refined APK rule; release gate remains open until final CI + Jason device check + call.
- README status rewritten (was stale at an early slice); guide/spec refreshed to candidate; versions bumped to 1.0.0, Android versionCode 1000 so it installs over 0.113.0.
- Accepted gaps named in ADR 0030, not hidden: checker/runtime/CLI host stay Rust bootstrap, frontend depth gap, breadcrumb/keystore-backup/CLA decisions still Jason/parked.

## 0.113.0 — Front-end super-hardening (Stage 1)
- tools/frontend.tc errors now match Rust code + line:column + message (`error TCxxx at L:C ...`) on invalid/unicode tables and 300 seeded token-soup cases; parity total 387 cases. Interpolation inner errors keep Rust inner-relative positions.
- Unicode whitespace: only space/tab/LF/CR are whitespace; NBSP/em-space/VT/FF/U+2028 outside text are TC001 exactly where Rust says so. New `\r` text escape (spec updated) so tools can name a carriage return; trim() workaround removed.
- Round-trip proof: all 28 repo .tc files re-emitted from the Rust AST, re-parsed by both front ends, canonical AST identical. Malformed UTF-8 is a plain host read failure, no panic.
- Speed measured (ADR 0029): frontend.tc parsing itself 7.25-7.46s debug / 2.05-2.06s release on the build VM. Depth gap accepted and boundary-tested: frontend 63 parens / 32 blocks / 31 nested List types vs Rust 127; clean TC006, never a crash. Checker/runtime migration stays after 1.0 (Jason's choice).

## 0.112.0 — Compiler front end in TangoCode
- `tools/frontend.tc`: lexer + parser for the whole spec'd language, written in TangoCode; shows canonical tokens + AST or the error code for one file.
- Parity test vs the Rust front end: all 28 repo .tc files (incl. frontend.tc parsing itself) + 17 valid + 28 invalid (each syntax code named) + 60 token-soup cases = 133 cases. Roadmap front-end Must ticked.
- Rust remains the bootstrap that runs programs; checker/runtime stay Rust. Named gaps (ADR 0028): spans/wording, speed, nesting depth cap 64 vs Rust 128, exotic unicode whitespace.

## 0.111.0 — Comment lock, tools in TangoCode, shell shrink
- Comments locked (ADR 0027, Jason 20 Dec): both `#` and `//`, `#` taught first; spec/guide/roadmap updated, CLI test covers both plus `#` inside text.
- `tango format` now runs embedded tools/format.tc (no Rust copy); formatter also collapses blank-line runs and drops leading blanks, indentation untouched. `tango test` report wording from embedded tools/test.tc; host still runs the program (no eval). Same CLI tests plus blank-collapse/pass/fail cases.
- Calculator page generated by running apps/calculator/screen.tc through new stdlib screen display/status/keypad/wide_button words; Rust keypad/page copy removed, shell only substitutes sanitised status. Roadmap tools + shell-glue Must items ticked.

## 0.110.0 — Spec/guide finish, equality verify, coverage
- Spec complete (docs/spec/language.md): grammar productions, types, every word, built-ins, stdlib surface, async/files semantics, bounds, all 57 diagnostic codes with examples. Guide v0.3 refreshed to match (was stale at 0.106, signing note superseded). Comment spelling left undecided — Jason's call, both lex.
- Equality verified across every value type; found and fixed map entry order and record field order comparing false (incl. nested). Nested Int/Decimal mixing stays TC204, now spec'd. Table tests expanded semantics + runtime.
- Coverage measured (docs/coverage.md, tools/coverage.sh): 81.4% lines total; CLI main 42.5% riskiest, closed with end-to-end CLI branch tests; shell/Android and async timing accepted in writing.

## 0.109.0 — Breakout game over reset
- Lives 0 now shows Game Over (win shows You Win); Start then full-resets score, lives, all 24 bricks, ball and paddle — progress no longer remains. Permanent test: Score 40 / 20 bricks at game over, frame stays Game Over, Start restores Score 0 Lives 3 and 24 bricks.

## 0.108.0 — Breakout lives display fix
- Page heading now mirrors the game's Score/Lives line on every draw; it was static HTML, so lives looked stuck at 3 on device while the program decremented them. Permanent tests: lives 3->2->1->0 then Start resets; shell heading update + malformed score line rejected.

## 0.107.0 — Security bounds: symlink sandbox
- File sandbox refuses symlink components (link-out escape found by probe), absolute/drive/UNC/backslash/.. forms; root is the program folder. Read/append size caps checked before loading/growing; ask input bounded; upper/lower growth capped.
- Bounds stated in spec/threat model with residual risks named (TOCTOU, per-value not total heap, per-task fuel). JNI externs catch unwind around whole body; Kotlin null = plain error. ADR 0026.

## 0.106.0 — Stdlib minimum: Option for absence
- Generic `maybe_first`/`maybe_last` return Option, generic `reverse`; first/last/remove keep Result. Collections gains maybe_largest/maybe_smallest/sum_decimals/reversed_text. Every stdlib module example-tested. ADR 0025.

## 0.105.0 — Inference decision: Function type annotation
- `Function<(Int) -> Int>` type written in annotations, parameters, results and nested types; mismatches teach. Closure as a function final expression now parses.
- ADR 0024: locals infer, function contracts stay explicit for 1.0, private-function inference deferred past 1.0.

## 0.104.0 — Modules minimum: public define + namespaces
- Module top level may contain define: `public define limit = 10` exports an immutable constant, plain define stays private. `public change` rejected; module change is TC223.
- Opt-in namespace `use "helpers.tc" as helpers` (helpers.double / helpers.limit / helpers.Person type, value and pattern); flat use unchanged; `use stdlib text as words` aliases stdlib. Same file under two namespaces = two copies, same namespace merges once. No re-export; parent imports tested; scope-aware renaming so locals shadow module names. ADR 0023.

## 0.103.0 — Error catalogue + spec start
- All 57 TC codes catalogued in code (single source), docs/errors.md and docs/spec/language.md; tango explain now covers every code incl. retired TC217/TC218/TC221/TC226 marked retired. Permanent test keeps code/docs/spec in step.
- Language spec started honestly (words/types/bounds/diagnostics; TODOs named, not frozen).

## 0.102.0 — Fuzz/property + examples in CI
- Deterministic seeded fuzz (6000 cases, no new deps): token soup + random bytes never panic lexer/parser. Seeded arithmetic property (200 cases) matches Rust.
- Every example runs in tests with expected output (12 golden + screen denied-safe + modules loader), so CI proves them.

## 0.101.0 — Stability phase starts: equality completed
- ADR 0022 + docs/roadmap-to-1.0.md: stable language first, testing woven in, less reliance last; Must list is the 1.0 cut line. Jason: no 1.0 yet.
- Result/Option/Angle/Duration compare by contents with ==/!=, recursively; functions/tasks/Unit (even nested) are TC204 instead of silently always-false. Semantics + runtime table tests (17 ok / 8 error cases).

## 0.100.0 — Breakout drag, sound, hardening
- Canvas touch/mouse drag paddle (validated coords, clamped), beep on wall/paddle/brick/life via validated draw command (50-2000Hz), hardening tests edges/collision/lives/invalid draw. Jason: no 1.0 yet.

## 0.99.0 — Breakout slice 1
- 2D proof starts (ADR 0021): stdlib game words, Breakout in TangoCode (ball/paddle/bricks/score/lives), canvas draw protocol validated by shell, 50ms frame taps. Bundled app switches calculator to Breakout; calculator retained. No sound/drag yet, 20fps slice not 60fps claim.

## 0.98.0 — Consistent signing proof
- Version bump only to prove consistent Android signing: Jason created his keystore and set all four TANGO_* GitHub Actions secrets on 18 Dec 2026, so CI should sign with his key instead of the ephemeral debug keystore. First consistently-signed install needs one uninstall over the old debug-signed app; later builds should update over it. No language changes.

## 0.97.0 — Own minimal Android host
- Breadcrumb proved panic cannot-unwind at wry/tao JNI IPC. Android drops wry/tao (ADR 0020): Kotlin MainActivity WebView, loadDataWithBaseURL, Tango.tap JavascriptInterface to UI thread to JNI nativeTap, evaluateJavascript. Rust catch_unwind, never panic across JNI. Desktop wry/tao unchanged.

## 0.96.0 — Breadcrumb diagnostic for the tap crash
- 0.95 still crashes on tap, and Termux logcat cannot read another app's logs (READ_LOGS is privileged), so the shell now records its own furthest stage in app-private storage, flushed at each stage: stage 0 started, stage 1 ipc received, stage 2 event loop received, stage 3 tap done, stage 4 evaluate_script returned, plus a panic hook appending the panic message. On launch the status line shows the previous run's last stage (e.g. "last run reached: stage 2 event loop received"), so one fresh install, one tap and a reopen names the crashing step. Path: /data/data/uk.tangocode.shell/files/breadcrumb.txt on Android (tao/wry expose no filesDir), TANGO_BREADCRUMB_FILE override, $HOME fallback. Breadcrumb text is sanitised so the page still contains no # or %. Diagnostic only; keep-or-remove after the tap path is proven is Jason's call.
## 0.95.0 — Tap crash: event loop owns session and webview
- Diagnosis: wry Android IPC (@JavascriptInterface) calls the handler synchronously on the JavaBridge thread over JNI with no panic guard; 0.94 ran the interpreter and evaluate_script there. Session taps also lacked the 32 MiB stack run_source uses, so a native stack-overflow crash was possible and uncatchable.
- Fix: IPC handler only enqueues the tap label as a tao user event; the event-loop thread owns the Session and WebView and alone executes taps/evaluates scripts. Start and tap run on a 32 MiB stack thread with panic guard. Malformed/over-long labels ignored with a status line. Page/scripts still contain no # or %.

## 0.94.0 — Consistent signing wiring, shell tests in CI, crash surface
- CI signing: if all four secrets (TANGO_KEYSTORE_BASE64, TANGO_KEYSTORE_PASSWORD, TANGO_KEY_ALIAS, TANGO_KEY_PASSWORD) are set, the keystore is decoded to a runner temp file and Gradle signs with it via environment, so builds update over each other; if none are set, CI logs a clear debug-fallback warning and uses the ephemeral debug keystore; partial secrets fail the build. No key is committed. Jason's keystore/secrets steps are in shell/android/README.md. First consistently-signed build still needs one uninstall over ephemeral-debug installs.
- Shell compile proof: Windows shell job now runs the shell unit tests (cargo test --lib), not just cargo check.
- Crash/status surface: status line distinguishes tap received / tap received, no output / error — press C; every tap updates the page, even with no program output.

## 0.93.0 — Blank screen root cause
- Android loadData truncates HTML at #; removed #display selector, status line added.

## 0.92.0 — Blank screen fix
- Revert to known-working EventLoop::new; display updates via shared WebView handle.

## 0.91.0 — Shell compile fix
- Correct tao EventLoopBuilder API.

## 0.90.0 — Shell tap re-render and keypad layout
- Calculator page is a 4-column grid with a display heading. Taps capture program output and update the display in the page; a panic in a tap no longer kills the app. versionCode 90.

## 0.89.0 — Android launcher activity fix
- Fresh install closed immediately with no error: the manifest launched wry's generated `WryActivity` directly, but wry 0.44 generates it as an `abstract class`, which Android cannot instantiate. Added concrete `MainActivity : WryActivity()` and pointed the manifest at it. Kotlin generation dir corrected to the package directory `java/uk/tangocode/shell`. CI now lists generated Kotlin, `unzip -l` the APK, and fails unless `lib/arm64-v8a/libtango_shell.so`, a dex, and MainActivity/WryActivity class strings are present. versionCode 89.

## 0.88.0 — Android bundled calculator
- Android `start_app` now runs the bundled calculator: `apps/calculator/screen.tc` embedded with `include_str!` and a matching keypad page (C, digits, + - * /, ., =) instead of the `<h1>TangoCode</h1>` placeholder with an empty program. Taps route to `on_tap` through the existing persistent Session. Android versionCode 88 / versionName 0.88.0. Signing documented in `shell/android/README.md`: CI debug keystore is ephemeral, so updating over an earlier install will fail until a consistent keystore (CI secret or Jason's release key) is used — uninstall first for now; no key is committed. Page re-render is still show-based, so the heading does not update on tap yet.

## 0.87.0 — Formatter keeps indentation + golden/async tests
- `tools/format.tc` no longer strips indentation: it removes only trailing whitespace and ends the file with one newline, same contract as `tango format` (which already trimmed trailing space only; now locked by an end-to-end test with an indented function, idempotent). Golden diagnostic table: 25 errors asserting exact code + key plain wording. Async/session tests: never-started, stop-before-start, stopped + double-await, double-start TC227, `when after` once, handler fault ends subscription, session reset + error recovery.

## 0.86.0 — Calculator evaluation + screen escaping
- Keypad `=` evaluates the display in TangoCode (no eval): + - * / with precedence, leading/sign-after-operator minus, exact Decimal, plain failures for bad sums and divide-by-zero, result chains into the next sum. `C` clear button added. Screen stdlib escapes HTML in page title/heading/paragraph/button labels and JavaScript-escapes tap labels, so `<script>` shows as words. Re-render still show-based.

## 0.85.0 — Panic audit + memory budget
- User-reachable panic paths become plain diagnostics: mutex poison recovery, parser/interpreter thread failure TC109, unreachable sites removed, Decimal scale checked/scientific display. Memory growth guard TC108: list/map 1,000,000 items, text 10,000,000 bytes (append/put/split/join/replace/concat/interpolation/read_file/ask/text). Malformed-input table expanded.

## 0.84.0 — Fuel reset
- Per run/tap, not lifetime.

## 0.83.0 — Option
- Option<T>, some(value)/none with expected-type context (TC228), exhaustive match some(name)/none (TC214), no silent show/drop (TC229). Mirrors Result. Equality deferred like Result; no try for Option; first/last/remove keep Result.

## 0.82.0 — Retry CI

## 0.81.0 — if/else final
- Both branches return satisfies function result.

## 0.80.0 — // comments
- // alongside #; division unaffected.

## 0.79.0 — AndroidX WebKit

## 0.78.0 — BuildConfig

## 0.77.0 — Retry Gradle

## 0.76.0 — JVM 17

## 0.75.0 — useAndroidX

## 0.74.0 — Kotlin 1.9.24

## 0.73.0 — Modern Gradle DSL

## 0.72.0 — Gradle wrapper 8.7

## 0.71.0 — Kotlin out dir

## 0.70.0 — SDK 30+34

## 0.69.0 — Gradle APK CI
- WryActivity manifest, generated Kotlin, jniLibs, assembleDebug artefact.

## 0.68.0 — Bindings in const block

## 0.67.0 — Binding braces in module

## 0.66.0 — Bindings in module
- Item macros inside mod android.

## 0.65.0 — Binding braces
- Curly delimiters per compiler help.

## 0.64.0 — Binding macro delimiters
- No semicolon after item macros.

## 0.63.0 — Binding domain uk_tangocode
- Per wry docs example form.

## 0.62.0 — wry android_binding
- Generate crate::android_binding module.

## 0.61.0 — android_binding domain/package
- tao pattern domain, package, activity, setup, main.

## 0.60.0 — Fix android_binding macro
- Single ident package per CI error.

## 0.59.0 — Shared shell run + Android binding
- lib.rs run(), tao android_binding cfg-gated.

## 0.58.0 — Android Gradle host scaffold
- shell/android minimal Gradle project.

## 0.57.0 — upload-artifact v6
- v5 still Node 20 per CI annotation.

## 0.56.0 — upload-artifact v5
- Remove remaining Node 20 annotation.

## 0.55.0 — APK artefact upload
- upload-artifact, checkout v5 (Node 20 warning fix).

## 0.54.0 — cargo apk --lib
- APK built+signed in 0.53 CI; cargo-apk panicked on bin+cdylib.

## 0.53.0 — Shell cdylib
- cargo-apk needs cdylib lib target.

## 0.52.0 — sdkmanager path
- Full ANDROID_HOME path in APK job.

## 0.51.0 — Honest CI + malformed tests
- No masked CI failures; SDK/NDK setup; 15 malformed cases.

## 0.50.0 — Android APK CI
- Debug-signed APK proof job (Jason decision 15 Dec).

## 0.49.0 — Error table tests
- 12 error cases.

## 0.48.0 — Value table tests
- 34 table-driven value cases.

## 0.47.0 — Diagnostic tests
- More diagnostic-code regression tests.

## 0.46.0 — Regression tests
- Hardening probes become permanent tests; coverage plan next.

## 0.45.0 — Option ADR
- ADR 0019 some/none design.

## 0.44.0 — Record field update
- person.age = 37 for change records, plain errors.

## 0.43.0 — Guide refresh
- Guide updated to 0.42.0 state.

## 0.42.0 — Path sandbox
- Files stay in the program folder; absolute/parent paths refused plainly.

## 0.41.0 — Format and test
- tango format / tango test in plain words; tools/format.tc in TangoCode.

## 0.40.0 — Fuel + threat model
- Statement fuel budget; docs/security/threat-model.md.

## 0.39.0 — Android spike config
- ADR 0018 minimal shell; cargo-apk metadata in shell.

## 0.38.0 — Session hardening (slice 4)
- Session reset; tap errors leave session usable.

## 0.37.0 — Stateful calculator (slice 3)
- Display state persists across taps in the session.

## 0.36.0 — Shell holds session (slice 2)
- One persistent Session per app in the shell.

## 0.35.0 — Persistent session (slice 1)
- Session API: state survives across taps. Shell wiring next slice.

## 0.34.0 — Bridge routing
- Shell taps route to on_tap(label) in TangoCode via run_tap.

## 0.33.0 — Characters and title_case fix
- text.characters; title_case("hello world") is "Hello World".

## 0.32.0 — Friendly float display
- sin(degrees(30)) shows 0.5. Stored value unchanged.

## 0.31.0 — Index assignment
- xs[0] = 9 with checked bounds, define protection, alias safety.

## 0.30.0 — Forward references
- Functions can be used before definition; mutual recursion works. Critical review doc added.

## 0.29.0 — Shell bridge transport
- Buttons post tap:<label> via window.ipc; shell prints bridge messages. Routing to closures next.

## 0.28.0 — Calculator face
- apps/calculator/screen.tc keypad page in TangoCode. Bridge next.

## 0.27.0 — Shell CI proof
- CI compiles shell/ (wry+tao) on Windows.

## 0.26.0 — Screen words and shell scaffold
- ADR 0017 wry+tao. use stdlib screen; page/heading/paragraph/button. shell/ separate crate.

## 0.25.0 — Plain-words CLI and build
- tango version / tango help / trying <pack> plain words (old -- forms still accepted). tango build for linux|windows|android.

## 0.24.0 — Notes proof app
- apps/notes in TangoCode: allow files, stdlib namespaces, ask loop, persistence. Fix: allow before use lines.

## 0.23.0 — Benchmarks and append fix
- tango benchmark; benchmarks/ suite; append 10k 2.20s -> 0.012s via shared lists + in-place growth.

## 0.22.0 — Stdlib namespaces
- use stdlib text/maths/collections; text.shout(...) namespaced calls; stdlib embedded, works anywhere. Overloads parked.

## 0.21.0 — Hardening, files, stdlib in TangoCode
- Bare when fixed; allow files permission + prompt; read/write/append/exists; stdlib text/collections/maths in .tc.

## 0.20.0 — Closures and when events
- function values with capture, map/filter, when every/after with stop.

## 0.19.0 — Friendly CLI (ADR 0014)
- Guided menu, new, run finds main.tc, try scratchpad, watch, fix, explain, help <word>, typo suggestions.

## 0.18.0 — Async graduated
- prepare/start/stop/await/wait stable; --experimental async accepted, not required.

## 0.17.0 — Async super-hardening
- wait/seconds/milliseconds gated TC226; Duration display in seconds; probes: stop-before-start, double-start, task fault, shared globals, exit-stop, 50 parallel tasks.


## 0.16.0 — Async pack (experimental, ADR 0012)
- `--experimental async`: `prepare`/`start`/`stop`/`await`, `Task<T>`, `wait(seconds(n))`/`wait(milliseconds(n))`, await returns Result, single-use, stop-at-exit. TC226 without flag, TC227 misuse.


## 0.15.0 — Text and modules graduated
- Super-hardening passed (unicode text, empty split/join, parse_int bounds, public/private records, nested paths, interpolation across modules); `join([], ...)` fixed. Text and modules are stable: flags accepted, not required.


## 0.14.0 — Modules super-hardening (still experimental)
- Transitive publics no longer leak (no silent re-export); nested relative paths resolve beside the importing file; diamond/duplicate `use` merges once; public name clashes TC222; module top-level statements TC223; `use` must be at top TC224; module count/depth limits TC225.


## 0.13.0 — Text pack (experimental, ADR 0011)
- `--experimental text` (repeatable): interpolation `"Hello {name}"`, `{{`/`}}` literal braces, split/join/trim/upper/lower/starts_with/ends_with/contains/replace on Text, parse_int. TC221 without flag.

## Unreleased

- Modules pack (0.12.0, ADR 0010, experimental): `use "x.tc"`,
  private by default, `public` to share, cycle/missing
  diagnostics TC218-TC220. Collections graduated in 0.11.0.

- Collections GRADUATED to stable (0.11.0, ADR 0009): flag
  still accepted, no longer required. Further hardening:
  first/last/remove (Results), function list parameters.
  Known limit: append clones, 10k appends ~4.9s locally —
  benchmark/optimisation work, not a correctness issue.

- Collections hardening (0.10.0): equality for lists/maps/
  records, sort, replace (Result), empty list/map annotations,
  hardening test battery. Still experimental. v0.9.0 tagged
  at 2a40a35.

- Collections iteration 2 (0.9.0): maps with Result lookup,
  keys/has/put, record patterns in match, structured errors
  (Result<T, Problem>). v0.8.0 tagged at 64b12b7.

- Experimental collections+records pack (0.8.0), ADR 0009
  accepted: lists, for each, checked indexing, records,
  length/append/contains behind `--experimental collections`
  (TC217 without the flag, TC107 index out of bounds).
  v0.7.0 tagged at fb7250d after device verification.

- Calculator engine (0.7.0), ADR 0008 accepted: Angle type
  with degrees/radians, maths built-ins with failure Results,
  ask/parse_decimal/text, advanced calculator written in
  TangoCode at apps/calculator/calculator.tc. v0.6.0 tagged
  at a6bc36b after device verification.

- Work order 2 slice 2e (0.6.0), ADR 0007 accepted:
  `Result<T, E>`, `success`/`failure`, exhaustive `match`
  with `=>`, `try` propagation, dropped-Result errors
  (TC212–TC216). v0.5.0 tagged at f8d60e0 after device
  verification.

- Work order 2 slice 2d (0.5.0), ADR 0005 accepted: `Decimal`
  fractional literals (exact, 28 significant digits, half-even
  rounding), division always Decimal (`7 / 2` is `3.5`), `%`
  remainder, explicit `Float64` with `pi`/`e`, checked
  conversions `Int(...)`/`Decimal(...)`/`Float64(...)`, type
  annotations on bindings, division-by-zero TC104, non-finite
  TC105, conversion failure TC106, malformed number TC019.
  v0.4.0 tagged at 7852c7c after device verification.

- Work order 2 slice 2c (0.4.0): `function name(param: Type) -> Type`
  definitions at top level, final expression as result, `return`
  for early exit, recursion with a 256 call-depth limit (TC103).
  Parameters are immutable; wrong arguments TC211, result
  mismatch TC210, `return`/nested function in the wrong place
  TC209, bad type names TC017, bad function headers TC018.
  v0.3.0 tagged at 776929f after device verification.

- Work order 2 slice 2b (0.3.0): `Bool` (`true`/`false`),
  comparisons (`== != < <= > >=`, not chainable), word logic
  `and`/`or`/`not` with short-circuiting, `if`/`else`/`else if`,
  blocks with lexical scope and shadowing, `while` loops with
  `break`/`continue` and a 1,000,000-iteration limit (TC102).
  Conditions must be Bool (TC208); `break`/`continue` outside a
  loop is TC207. Tagging policy: every successful version is
  tagged (`v0.1.0`, `v0.2.0` backfilled 14 December 2026).

- Work order 2 slice 2a (0.2.0): statements with newline endings
  (semicolons optional), `define`/`change` bindings, assignment,
  `show(...)` output (ADR 0002), `Text` literals with escapes and
  `+` joining, integer `+ - *` with precedence and unary minus,
  `#` comments, CRLF/LF equivalence. New `tango-semantics` crate:
  name resolution with did-you-mean suggestions, mutability and
  type checking (Int/Text/Unit) before anything runs, plain-English
  diagnostics TC007–TC013 and TC201–TC206. Bare-expression
  auto-print ends; output only through `show`. Windows x86-64
  first-class: CI matrix gains `windows-latest` (ADR 0004).
  Vision recorded as ADR 0003 (simple to mammoth).

- MIT licence added (chosen by Jason, 13 December 2026).
- Work order 0: repository audit, README, `.gitignore`, decisions log,
  spec and usability-test docs, Linux CI (x86-64 and ARM64).
- Work order 1: smallest executable slice — lexer with byte spans,
  parser (integer literals, `+`, parentheses), iterative checked
  interpreter behind a `Host` interface, `tango run` / `tango check`
  CLI, stable diagnostic codes TC001–TC006 and TC101, golden tests
  for valid output, malformed input and overflow. No dependencies.
