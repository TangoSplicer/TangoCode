# TangoCode

A general-purpose, beginner-approachable but advanced-capable programming
language for scripting, Linux and Windows desktop software and Android
applications. Development is Termux-first. Since 1.4.0 the front end,
checker and runtime that run user programs are written in TangoCode
itself (`tools/runtime.tc`); Rust is the thin host and bootstrap that
executes that runtime and keeps the process, filesystem, sandbox and
shell boundaries (ADR 0034).

> **Status: v1.6.0 reusable game stdlib** (tagged Latest at
> b3bee7a, CI #594 green, Jason Termux game.tc golden +
> emberfall-ok and APK opens/works 22 Dec 2026; switch-over
> complete since v1.4.2, 1.5.0/1.4.0/1.4.1 untagged;
> 1.6.1 A1-A4 fix batch in progress). The language is specified in
> `docs/spec/language.md` and frozen for 1.0: define/change,
> functions and closures, records, lists/maps, Result/Option/match/try,
> exact Decimal + explicit Float64, modules, async
> prepare/start/stop/await, `allow files` with a symlink-safe sandbox,
> and a plain-words CLI. Proofs: scientific calculator, notes app,
> Android APK (own Kotlin host, consistent signing), Breakout 2D game; Emberfall side-scroller on reusable game stdlib words (scenes/entities/tilemap/collision/sound/save, v1.6.0 tagged Latest; APK save denied until shell file consent).
> Known limits are named in `docs/decisions/0034-complete-switch-over.md`.
> 1.9.0 pushed CI #658 Jason verified untagged; local 1.10.0 Wordfall adds opt-in `stdlib/engine.tc`,
> the reusable game engine layer over `stdlib/game.tc` (ADR 0038);
> Emberfall does not import it.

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
