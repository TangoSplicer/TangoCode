# ADR 0045 — Automatic saves, FPS, Phase 6-9 foundations (1.16.0)

Status: local, not pushed/tagged (31 Dec 2026). Jason's
1.15.1 numbered device results (31 Dec): Termux all ok
(testing FAIL line is the intentional example);
Emberfall install-over ok, 3s start, move/jump good,
saves slow but work, No saves works, panel disappears,
FPS good idle with slight drop at platform/enemy, and
saves should be automatic in the background; Wordfall
install-over errored, uninstall + fresh install done,
saves ok once game over otherwise panel remained until
new game, 3s start, FPS could be a tad better,
controls/catch ok; Orbitfall all works, 3s start,
bounces forward/back, boundaries need adjusting, FPS
ok could much improve. Fixes first, then the next
Phase 6/7/8/9 lot, records headers+tails, numbered
test list. v1.7.1 remains tagged Latest.

## Fixes

1. **Automatic background saves, all three games.**
   Consent once (Allow saves): best/scores/settings
   save themselves. Sound/profile/import persist
   silently, panel stays shut; it opens only on
   explicit Scores/Export and clears immediately on
   Start/import/consent/delete (Wordfall panel-remains
   and Orbitfall reset-panel fixed; permanent shell
   tests). A best change mid-run only marks pending;
   the write flushes on Pause, at a terminal scene, or
   every 240 ticks — never on the catch/gem/bounce
   frame. Honest scope: debounced automatic saving
   inside the game session, not a host background
   thread. Persist failure keeps the action visible
   ("... - saves are off"). Messages: "Saves on -
   automatic" / "Saves off".
2. **Orbitfall boundaries.** Radius-aware,
   depth-dependent side walls so the projected circle
   stays inside the 360 canvas at every depth, depth
   clamped 8..20, ceiling, speed caps, visible arena
   border. Permanent shell test mashes
   Jump/Left/Right/drag 600 frames asserting every
   drawn centre on canvas. Orbitfall also gains the
   full save layers (sound/scores/export/profile/
   import/consent/delete) and automatic best.
3. **FPS.** Page frame timer 33ms -> 16ms (one fixed
   step per tap, not two); no thread spawn per tap
   (session driver already owns the big-stack thread);
   draw-script built in place; text values shared
   (`Arc<str>`, cloning a value no longer copies the
   string at either interpreter layer; permanent
   sharing assertion); Orbitfall frame path flat
   parallel lists with inlined step/collide/project
   arithmetic (same numbers as physics3d words;
   starting spheres still validated through
   physics3d). Measured frame:33 (two steps, build VM
   release, stripped shell probe, 120 taps/segment):
   Wordfall 17.85/19.95/22.50 -> 16.88/19.34/20.03,
   Emberfall 63.60/50.61/48.38 -> 61.97/47.57/46.92,
   Orbitfall 170.55/165.79/165.80 (first measured,
   record-heavy path) -> 66.45/68.20/66.75 ms/frame.
   Per-tap work on device also halves with the 16ms
   timer; phone fps is Jason's FPS-line report, not
   claimed here.

## Phase 6/7/8/9 next lot (all TangoCode stdlib)

4. **Phase 6**: `stdlib/bytecode.tc` measured bytecode
   subset (expression compiler + stack VM, steps/
   deepest measured, step-limit refusal, checked int
   range, constants deduped; no floats/lists/records/
   functions — not a production compiler, dedupe of
   the triple frontend/checker copies still open);
   `stdlib/corpus.tc` 48 test-corpus cases ported
   using testing.tc words. Examples: 25 + 48 checks.
5. **Phase 7**: gui.tc native-ish widget tree
   (flat parent-id, cycle = plain failure), focus,
   keyboard validation, text-field editing. Still
   canvas-drawn, not native widgets. Example +12.
6. **Phase 8**: assets.tc FNV-1a 64 hash (exact for
   printable ASCII, non-ASCII labelled code 63; not a
   file-bytes/security hash) and load pipeline plan
   (topological order, cycle/missing/duplicate/cap
   failures). Example +13. In-APK asset-loading proof
   still not device-proven.
7. **3D**: physics3d.tc axis-aligned boxes (overlap,
   least-axis collide, room step; no rotation) and
   camera (yaw/pitch, projection; draw_boxes is a
   rectangle approximation). Example +24.
8. **Phase 9**: `stdlib/connected.tc` sandbox-gated
   foundations only: declaration required (purpose,
   exact hosts, GET/HEAD, byte cap, user agreement),
   https allow-list address checking, request plans
   ("plan only, nothing sent"), reply checker. No
   network execution word exists. Example +20.

New stdlib modules registered in the embedded table
(3 lines, crates/tango-runtime). Example goldens in
the every-example core test. versionCode 11600, CI
floor above 11501. Update-over standard unchanged:
Wordfall's one-time fresh install is done (Jason,
31 Dec), so 1.16.0 should update over all three if
package/cert/versionCode stay standard — device proof
owed. Push/CI + Jason numbered checks owed; no tag
without his device verification.
