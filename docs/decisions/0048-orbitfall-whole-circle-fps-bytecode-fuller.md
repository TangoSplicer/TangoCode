# ADR 0048 — Orbitfall whole-circle boundary, frame FPS, fuller bytecode

Date: 2 Jan 2027. Status: implemented local 1.19.0, not pushed/tagged.

Jason 1.18.2 (head 6d4e054, CI #821 green): Termux exact; Emberfall works FPS laggy; Wordfall install-over, movement/drop FPS slight drop over a minute; Orbitfall stress ok but screenshot yellow sphere half above top arena; saves work; startup similar.

Decision: fixes before queued work. Orbitfall physics ceiling/side/floor are depth-aware and draw-time centre is clamped a full radius inside arena inner edges (8/352/74/406), independent of physics state, so whole circle cannot cross. Shell mash asserts tightened to those edges.

FPS: frame dispatch/cache, locals across fixed steps, dirty HUD/cached draw segments, scalar/zone Emberfall, Wordfall burst slots/no particle scan, Orbitfall scalar unrolled spheres/pairs. VM frame:33 interleaved ratios: Emberfall idle/move 1.41/1.40x, stress probe 3.83x; Wordfall 8.67/8.72x, stress 3.22x; Orbitfall 1.41/1.44x, stress 2.54x. Stress entities tick-driven triangle waves (same counts/draw load, motion changed), so stress not directly comparable. Phone FPS unverified.

Bytecode after dedupe: stdlib/bytecode.tc expanded to Int/Decimal/Float/text/collections/records/functions/closures/Result/Option/match/try/for/break/continue/builtins, 98 example checks. Gaps: modules/show/ask/files/Angle/Duration/tasks/when plain failures; no type checking; caps below language; meta-circular import/check cost high (check 44.6s VM), not a speed win and not production compiler/VM switch-over.

1.19.1: Windows identical_frame_is_ack_only_with_fps flake — deterministic frame_draw_script seam, fixed frame_ms table, no live behaviour change; versionCode 11901.
