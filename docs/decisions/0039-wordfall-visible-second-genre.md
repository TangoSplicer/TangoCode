# ADR 0039 — Wordfall visible second genre

Status: accepted, implemented 1.10.0 local, device test owed.
Date: 23 December 2026.

Jason feedback on 1.9.0: engine building was not visible or
testable in the bundled game. Standing rule: future slices
must be visible/testable in the bundled game/APK, or
explicitly say why not.

Decision: second genre is Wordfall (`apps/wordfall/screen.tc`),
bundled beside Emberfall. Shell page switch buttons
(Emberfall / Wordfall) are shell UI intercepted like consent
taps, never program input; switching stop-old-first restarts
the session (1.7.1 lesson). Each game keeps its own save
folder and remembered consent (`emberfall`, `wordfall`).

Wordfall visibly integrates engine.tc menu/HUD/dialog words,
game.tc particles/save/sound, falling-letter gravity, basket
input (held left/right, drag, jump nudge), pause, lives,
score/best. Emberfall remains accessible via switch.

Deferred, untouched: 1.8.0 moving-platform speed and save
crash (Jason deferred); 1.8.0/1.9.0 untagged.


1.10.1 (24 Dec 2026, Jason): Wordfall switch crashed on device; one game per APK build, no switch — CI builds Emberfall and Wordfall APK artifacts separately, distinct labels/packages/save folders.

1.10.2 (24 Dec 2026, Jason: letters drop too fast): sub-pixel fall, first word ~4.1s to fall (was ~0.9s), cap rises per completed word to ~2.45s, HUD Speed 1-6 visible. 1.10.1 verified: Jason second pull reached a3b5736, tango 1.10.1, wordfall-ok (earlier pull predated push landing in his clone view; discrepancy resolved).
