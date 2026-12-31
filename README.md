# TangoCode

A general-purpose, beginner-approachable but advanced-capable programming
language for scripting, Linux and Windows desktop software and Android
applications. Development is Termux-first. Since 1.4.0 the front end,
checker and runtime that run user programs are written in TangoCode
itself (`tools/runtime.tc`); Rust is the thin host and bootstrap that
executes that runtime and keeps the process, filesystem, sandbox and
shell boundaries (ADR 0034).

> **Status: 1.16.1 local, not pushed/tagged** (CI #777 Windows shell save fix: Orbitfall whole-pixel shine, AST CR/backslash escape, CRLF saves, transient file-lock retry; ADR 0045 1.16.0:
> automatic background saves all three games, Orbitfall
> boundaries + save layers, FPS timer/thread/text/frame
> work, Phase 6 bytecode subset + corpus, Phase 7 GUI
> tree/keyboard, Phase 8 asset hash/pipeline, 3D boxes/
> camera, Phase 9 connected plans sandbox-gated, no
> network execution; update-over docs/update-over.md).
> 1.15.1 pushed 81a9c57 CI #763 green, Jason device-tested
> 31 Dec (3s starts all games); v1.7.1 tagged Latest 40c390f.
> Language specified in `docs/spec/language.md`, frozen for 1.0.
> Proofs: calculator, notes, Emberfall + Wordfall + Orbitfall
> one game per APK, reusable game/physics/engine/testing/
> gui/assets/physics3d/bytecode/corpus/connected stdlib. Known limits:
> `docs/decisions/0034-complete-switch-over.md`, roadmap deep-dive
> section, Do-Not-Claim list. ADR index: `docs/decisions/README.md`.

## Try it

```sh
cargo run -- run examples/hello.tc
# Jason
# 14
# 15

cargo run -- check examples/hello.tc  # check only, quiet on success
cargo test                            # full test suite
```

`examples/hello.tc` is the first real program:

```text
define name = "Jason"
change score = 2 + 3 * 4
show(name)
show(score)
score = score + 1
show(score)
```

Output is `show(...)` (ADR 0002). Every successful version is
tagged on GitHub (`v0.1.0`, `v0.2.0`, …) once it is CI-green on
Linux/Windows and device-verified in Termux. Beginner-friendliness is decided
by Jason and Muse against stated principles, with no outside help;
the vision — simple to mammoth, calculator to game design, keeping
security, speed and beginner-friendliness — is ADR 0003, and Windows
x86-64 is a first-class target alongside Linux (ADR 0004).

Malformed programs produce a located diagnostic, never a crash:

```text
error[TC001]: unexpected character `&`
 --> bad.tc:1:8
  |
1 | show(2 & 3)
  |        ^
```

## Layout

| Path | Purpose |
| --- | --- |
| `crates/tango-syntax` | Lexer, parser, AST, diagnostics (stable codes TC001…) |
| `crates/tango-semantics` | Name resolution, mutability and type checking (TC2xx) |
| `crates/tango-runtime` | Interpreter and the `Host` interface to the outside world |
| `crates/tango-cli` | The `tango` command (`run`, `check`) |
| `examples/` | Example `.tc` programs |
| `docs/spec/` | Language specification as it is settled |
| `docs/decisions/` | Architecture decision records |
| `docs/usability/` | Beginner usability test plans and results |

Core crates have **no external dependencies**. Shell uses wry/tao on desktop and jni on Android.

## Design principles (from the v0.2 guide)

- Beginner-friendly does not mean English-like. Keywords so far:
  `define` (immutable), `change` (mutable), `show` (output),
  `function`, `if` (condition), `when` (event subscription),
  `prepare`/`start`/`await` (tasks).
- Async is a core language feature, designed early, built in slices.
- Performance order: runtime speed, then security, then safety, then
  compiler performance, then start-up. Security and safety are never
  traded away for speed.
- First application: a scientific calculator, engine first.
- Open source under the [MIT licence](LICENSE).
- Work happens ad hoc, in small tested slices. Success is measured on
  all of: time-to-first-program, build speed, code readability, and
  completing the calculator.



1.10.1 (24 Dec 2026, Jason): Wordfall switch crashed on device; one game per APK build, no switch — CI builds Emberfall and Wordfall APK artifacts separately, distinct labels/packages/save folders.

1.10.2 (24 Dec 2026, Jason: letters drop too fast): sub-pixel fall, first word ~4.1s to fall (was ~0.9s), cap rises per completed word to ~2.45s, HUD Speed 1-6 visible. 1.10.1 verified: Jason second pull reached a3b5736, tango 1.10.1, wordfall-ok (earlier pull predated push landing in his clone view; discrepancy resolved).

1.11.1 (24 Dec 2026, local, not pushed/tagged): CI #696 red only Windows shell test tap_script_runs_on_big_stack_and_reports: 1.11.0 raised tap-label cap 64->128 chars for import codes, test still asserted 65-char label ignored (Windows job is where shell tests run; other jobs green, APKs built, per parent report). Not a Windows path difference — stale assertion. Fixed test boundary table: empty ignored, 65 and 128 reach program, 129 ignored. Version 1.11.1.

1.11.0 (24 Dec 2026, pushed CI #696 red Windows shell test only): Wordfall miss crash fixed (tail if/else gave Unit; Decimal lives bar froze canvas), save-store layers visible in both games (sound, top-5, profile name, export/import code, delete-my-data), frame cost Wordfall 76-132 -> 22-26ms and Emberfall 388-436 -> 74-95ms per frame:33 on the build VM, FPS line in both APKs. Jason: breadcrumbs keep permanently; Memory Room phone overlap fixed and verified by Jason. 1.10.2 CI #683 head 2a82d00 Jason verified works/speed better.

1.12.0 (24 Dec 2026, local, not pushed/tagged): Jason 1.11.1 screenshots/report — Wordfall loading page said Emberfall, letter speed good, repeated taps one direction slowed input, full correct word caused slowing, Game Over works (score 69, saves off), Emberfall save still crashes, FPS to improve way further. Fixes: loading/error label per game from CI tangoLabel via BuildConfig; input coalesced/bounded in page JS and Kotlin (duplicate down/up dropped, opposite cancels, cap 8, protected start/pause/consent/delete, frames rotate not starve, movement taps no breadcrumb sync I/O); save checksum single-parse/host split (same checksum values, old saves verify), word-complete saves only when best changed, huge-best import overflow fixed, restart failure falls back to playable file-denied session, staged save/consent breadcrumbs (kind only). Frame frame:33 VM Wordfall 21.3/25.4/27.9 -> 16.9/19.3/20.0ms, Emberfall 96.4/91.0/74.6 -> 62.3/50.0/47.6ms; word-complete ~161-163ms, Emberfall won frame 207-247ms (baseline contended, ratios evidence). Emberfall save crash not reproduced locally; hypothesis seconds-scale save freeze/watchdog or consent-restart peak, device root cause unverified — breadcrumb/status is evidence if recurs. ADR 0041.

1.13.0 (25 Dec 2026, local, not pushed/tagged): deep-dive fixes — popup clears on new game both games, consent/delete live file gate no session restart, CI asserts signing fingerprint/package/versionCode and fails with no secrets, runtime prewarm/load cache + startup budget, deep dive inserted into roadmap (deviations/newcomer/3D/Memory Room/action register mapped, nothing dropped). ADR 0042. Jason device test owed after push/CI; v1.7.1 remains tagged Latest.

1.13.1 (25 Dec 2026, local, not pushed/tagged): signing-assert fingerprint transcription fix only. 1.13.0 expected 8c9814f2550f2bfe0ccb7f6de37dfeae0a0d8ce5b6a7e83ce1c1e3b8eb8afb50 was wrong after the 8c9814f2 prefix (browser-report transcription); actual consistent cert is 8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c. Both are 64 hex chars, so CI now asserts exactly 64 lowercase hex chars for expected and actual (naming lengths) before comparing, and versionCode floor rises to above 11300 (11301). No language/game change; 1.13.0 deep-dive fixes ride along unverified on device. Jason APK update-over test still owed after push/CI; v1.7.1 remains tagged Latest.

- 1.14.0 (30 Dec 2026, local, not pushed/tagged): Jason 1.13.1 — Wordfall will not update over, Emberfall ok; Wordfall start 11s, Emberfall 13s; both saves allowed/not banner visible, no save crash reported (recorded verified as reported; popup/persistence not separately confirmed). Update-over standardised in docs/update-over.md (package per game, one cert fingerprint, versionCode major*10000+minor*100+patch strictly rising, CI asserts all three, one-time uninstall if installed cert differs, export code first). Startup snapshot ADR 0043: checked AST snapshots shipped for both games, shell starts from snapshot skipping lex/parse/check; VM session start Wordfall 8.486s -> 1.583s, Emberfall 9.085s -> 1.955s; Kotlin nativeStart before WebView setup. Snapshot equality + malformed-table tests permanent. Phone start/update-over unverified; v1.7.1 remains tagged Latest.

- 1.15.0 (30 Dec 2026, local, not pushed/tagged, ADR 0044): Jason blast-roadmap chunk, all stages: (1) physics joints/springs, continuous swept collision, sleeping bodies, islands in stdlib/physics.tc; (2) Phase 6 stdlib/testing.tc check/expect/report + examples/testing.tc, CLI run/check argument logic in tools/cli.tc run-plan (host carries out plan, malformed = usage), dedupe/bytecode measured note only (frontend 1852 + checker 4112 parity lines beside runtime.tc 10434; no fake compiler); (3) Phase 7 stdlib/gui.tc widgets/layout/events validated + examples/gui.tc, sandbox safe_path/safe_asset_name words, no network; (4) Phase 8 stdlib/assets.tc manifest/hash/version/licence validation + examples/assets.tc (hash is a checksum, not security); (5) 3D stdlib/physics3d.tc Vec3/Mat4, sphere gravity/plane/sphere collision, perspective projection + examples/physics3d.tc, third app Orbitfall (apps/orbitfall/screen.tc, falling/bouncing projected spheres) own shell feature orbitfall + CI third APK tangocode-orbitfall-apk package uk.tangocode.shell.orbitfall label Orbitfall signing assert/versionCode 11500 floor above 11400, startup snapshot shipped (VM start 3.531s source -> 0.821s snapshot; Emberfall/Wordfall snapshots byte-identical). One game per APK, update-over standard unchanged, breadcrumbs keep. Push/CI + Jason device test owed; Memory Room 1.15.0 node owed parent-side (artifact actions unavailable worker); v1.7.1 remains tagged Latest.

- 1.16.1 (31 Dec 2026, local, not pushed/tagged): CI #777 head 581fb66 Windows shell 6 save tests failed (parent report). Root cause reproduced locally: Orbitfall shine = drawn / 4 is Decimal, draw line carried circle 108.5 206.5 5.5, shell int validator rejected whole draw (draw ignored) in every Orbitfall save/panel test; fixed whole-pixel Int((drawn - drawn % 4) / 4), snapshot regenerated. Hardening batch: AST atom() escapes backslash/CR (runtime+checker) so CRLF/backslash literals survive snapshot CRLF folding (game.tc save replace CRLF literal exposed length-prefix corruption, TC109); .gitattributes *.tc eol=lf; save_ok/save_value/from_saved normalize CRLF; consent/delete/driver file writes retry Windows sharing violation (raw OS 32)/PermissionDenied; save_test_root unique per call; shell CI tests run --release (device-matching profile). versionCode 11601, CI floor above 11600. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
