# ADR 0035 — Phase 5 game stdlib and save consent

Date: 22 Dec 2026. Status: accepted/verified for the stdlib
slice (v1.6.0 b3bee7a, CI #594 green, Jason Termux game.tc
golden + emberfall-ok, APK opens/works 22 Dec, tagged Latest);
save consent in the shell is **not** implemented — see below.

## Decision

Reusable game code lives in TangoCode, not in one game
(Jason, 22 Dec 2026: reusable background code over polishing
one game). `stdlib/game.tc` provides pure-value words any
genre can use — scenes, entities, tilemaps, collision boxes,
fixed-step plan, held-input direction, sound effects and
save games — with no hidden module state. Emberfall
(v1.5.1 tagged 1a7af3c; 1.5.0 untagged) is rebuilt on those
words as the proof, and `examples/game.tc` proves them
without a canvas.

Save games are `key=value` text through the existing
`allow files` sandbox (ADR 0016/0026): `save_game`/
`load_game` return a failure value when the host denies
files, never a crash.

## Honest limit: APK save is denied today

The Android/desktop shell host denies files
(`allow_files` false, no Kotlin consent prompt or files
root wired), so Emberfall's best-score save is ignored in
the APK and does not persist. This is not claimed as
working. Wiring it needs a shell slice: an app-private
files root plus an explicit consent surface, sandbox rules
unchanged, then Jason's APK check (save, restart, score
still there) before any claim. Until then save works only
where the host grants `allow files` (e.g. Termux/CLI).

Phone fps/responsiveness numbers are likewise unverified;
the Emberfall VM test cost 44-45s (vs 26.42s at 1.5.1) is
the recorded meta-circular cost of reusable calls.
