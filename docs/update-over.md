# Updating the apps over an existing install (standard, 1.14.0; Orbitfall added 1.15.0)

Jason, 30 Dec 2026: Wordfall 1.13.1 would not update over,
Emberfall was fine. This is the standard so it stays fixed.

## The identity that must never change

Android installs an APK over an existing app only when all
three match the installed app:

| Part | Emberfall | Wordfall | Orbitfall |
|---|---|---|---|
| Package | `uk.tangocode.shell` | `uk.tangocode.shell.wordfall` | `uk.tangocode.shell.orbitfall` |
| Signing certificate SHA-256 | `8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c` | same | same |
| versionCode | strictly greater than installed | strictly greater than installed | strictly greater than installed |

- Never change a package name or suffix. A new package is a
  new app beside the old one, with its own save folder.
- Never change the signing key. The four `TANGO_*` GitHub
  secrets sign every shipped APK; CI fails loud when they
  are absent (no ephemeral fallback key since 1.13.0).
  Back up the keystore and passwords offline — losing them
  ends update-over for every installed copy.
- versionCode only ever rises: `major*10000 + minor*100 +
  patch` (1.15.1 = 11501), bumped every shipped build,
  including fix-only builds. Android refuses a downgrade.

## What CI asserts on every APK (all three games)

In `.github/workflows/ci.yml`, per game, before upload:

1. `apksigner verify --print-certs` fingerprint equals the
   expected certificate above, exactly 64 lowercase hex
   chars, expected and actual printed with lengths.
2. `aapt dump badging` package equals that game's package.
3. APK versionCode equals `shell/android/app/build.gradle`
   and is above the previous shipped floor (11500 at
   1.15.1; raise the floor each release).

A green run with these asserts means the APK updates over
any install carrying the same package and certificate with
a lower versionCode. It does not prove what certificate an
already-installed copy carries.

## When update-over still errors: one-time uninstall

If the installed copy was signed with a different
certificate (for example an early ephemeral debug build),
Android refuses every later APK, however correct. No code
change can fix that copy. Once only:

1. In the game, tap Export and keep the code (uninstall
   deletes the app-private save folder and consent).
2. Uninstall that game only.
3. Install the new APK, Allow saves, Import code.
4. Every later build updates over normally.

Wordfall is the expected case at 1.14.0 (Emberfall already
updates over, Jason 30 Dec 2026); whether Wordfall's
installed certificate differs is unverified until the
install-over attempt and, if it errors, the one-time
uninstall above succeeds.

1.15.1 note: shipped snapshots are LF (`.gitattributes`
`*.snapshot text eol=lf`) and the host folds CRLF checkouts
to LF before starting a snapshot session.

1.16.0 note (31 Dec 2026): Jason device-tested 1.15.1 —
Emberfall and Orbitfall installed over, Wordfall errored
and he did the one-time uninstall + fresh install above.
1.16.0 (versionCode 11600) should therefore update over
all three games if package/cert/versionCode stay standard;
device proof owed, not claimed. Starts were 3s in all
three games at 1.15.1.

1.16.1 note (31 Dec 2026): versionCode 11601, CI floor above 11600; 1.16.1 (31 Dec 2026, local, not pushed/tagged): CI #777 head 581fb66 Windows shell 6 save tests failed (parent report). Root cause reproduced locally: Orbitfall shine = drawn / 4 is Decimal, draw line carried circle 108.5 206.5 5.5, shell int validator rejected whole draw (draw ignored) in every Orbitfall save/panel test; fixed whole-pixel Int((drawn - drawn % 4) / 4), snapshot regenerated. Hardening batch: AST atom() escapes backslash/CR (runtime+checker) so CRLF/backslash literals survive snapshot CRLF folding (game.tc save replace CRLF literal exposed length-prefix corruption, TC109); .gitattributes *.tc eol=lf; save_ok/save_value/from_saved normalize CRLF; consent/delete/driver file writes retry Windows sharing violation (raw OS 32)/PermissionDenied; save_test_root unique per call; shell CI tests run --release (device-matching profile). versionCode 11601, CI floor above 11600. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.17.0 (1 Jan 2027, local, not pushed/tagged, ADR 0046): Jason 1.16.1 — Termux all exact; Emberfall install-over 2s FPS better, stress test requested; saves all passed; Wordfall install-over 2/3s catch/miss/game over, slight FPS drop on catch, saves passed; Orbitfall install-over 3s FPS good, balls out through top line, saves passed; no other issues. Fixes: depth-aware Orbitfall ceiling (py <= 1+222*z/220), shell mash asserts whole circles in arena; visible Stress test button all games (Emberfall 60 sparks+12 goblins, Wordfall 48 letters, Orbitfall 24 spheres); Wordfall flat 64-slot particle ring, no record/append on catch frame. Phase 6: bytecode compile_block/run_block (define/change/assign, if/else, while, final value), examples 25->37 checks; dedupe stale frontend/checker headers corrected, triple-copy dedupe still open. versionCode 11700, CI floor above 11601. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.1 (1 Jan 2027, local, not pushed/tagged): CI #805 loop-limit parity fix. Root cause: ADR 0047 scaled every bootstrap execution to driver caps (loop 100M), so parity reference accepted loops user runtime stops at 1M. Fix: run_source_bootstrap restored to user contract caps (1M loop/256 depth/50M fuel); generated spine frontend/checker tools use explicit scaled entry point; permanent bootstrap_caps_are_user_contract_spine_caps_scaled (loop 1000001 + depth 300 both sides). versionCode 11801, CI floor above 11800. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.18.2 (1 Jan 2027, local, not pushed/tagged): Windows spine drift CRLF fix. Generated .tc LF-pinned but tools/spine/*.part were not, so Windows CRLF checkout made drift comparison fail on line endings alone. Fix: normalize CRLF to LF both sides in spine_generated_tools_match_parts (lone CR preserved, content drift still fails), .gitattributes tools/spine/*.part text eol=lf, permanent spine_drift_comparison_normalizes_crlf (CRLF equal, content unequal, lone CR). versionCode 11802, CI floor above 11801. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.

- 1.19.0 (2 Jan 2027, local, not pushed/tagged, ADR 0048): Jason 1.18.2 head 6d4e054 CI #821 green, Termux exact, Emberfall works FPS laggy, Wordfall install-over movement/drop slight FPS drop, Orbitfall stress ok screenshot yellow sphere half above top arena, saves work, startup similar. Fixes: Orbitfall depth-aware physics + draw-time whole-circle clamp inside 8/352/74/406, shell mash asserts tightened; FPS frame dispatch/cache/locals/dirty HUD/scalar zones/burst slots/unrolled Orbitfall, VM frame:33 ratios Emberfall 1.41/1.40/stress3.83x, Wordfall 8.67/8.72/3.22x, Orbitfall 1.41/1.44/2.54x (stress motion tick-driven, phone FPS unverified). Bytecode fuller language subset 98 checks (functions/closures/collections/records/Result/Option/match/try/for/builtins; modules/IO/Angle/Duration/tasks gaps, no type checking, import check 44.6s VM, not production compiler). versionCode 11900, CI floor above 11802. Push/CI + Jason numbered checks owed; v1.7.1 Latest.
- 1.19.1 (2 Jan 2027, local, not pushed/tagged): Windows shell identical_frame_is_ack_only_with_fps flake fix. Live-session test asserted on wall-clock FPS value and a title frame repeating exactly under CI load; replaced with deterministic frame_draw_script seam + fixed frame_ms table (0/0.4/16/33/100/1000ms, exact fps text, identical ack-only, changed redraws). No live behaviour change. versionCode 11901, CI floor above 11900. Push/Windows CI + Jason numbered checks owed; v1.7.1 Latest.
