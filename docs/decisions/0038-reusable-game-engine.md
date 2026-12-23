# ADR 0038 — Reusable game engine layer (1.9.0)

Date: 23 Dec 2026. Status: implemented locally 1.9.0, not
pushed/tagged; Jason Termux proof owed (engine example
golden). No shell/Android change, so no APK check is owed
for this slice; Emberfall is deliberately untouched.

## Decision

The Phase 5 sprites/animation/camera/UI/audio/input/levels
item lands as a new opt-in stdlib module, `stdlib/engine.tc`
(`use stdlib engine`), written entirely in TangoCode over
`stdlib/game.tc`. It is a separate module, not more lines
in `game.tc`, because importing `game` already costs
seconds of module parse/check on a phone and Emberfall's
frame budget and the deferred Allow-saves crash/speed
reports must not get worse: a game that does not import
the engine pays nothing, and Emberfall's playing loop,
save path and startup are byte-for-byte what they were.
The only Rust change is the one-line embedded-stdlib
registration every stdlib module has.

Everything is plain values in, plain values out — records
a game holds and passes through words, no hidden state,
no macro ECS:

- Sprites/animation: checked shape-sprite sheets
  (`sprite_sheet`, frame origins), looping/one-shot/
  ping-pong animation frames, `sprite_draw`/`sheet_draw`
  with flip and tint (validated colour names; unknown
  tints keep the sprite's own colour). Image assets remain
  Phase 8.
- Camera: follow with smoothing clamped to the world,
  zoom percent with world/screen conversion both ways,
  deterministic decaying shake, fade/wipe transitions
  naming which scene to draw.
- Scene stack: push/pop/replace/tick, only the top ticks,
  depth capped at 16, popping the last scene is a failure.
- UI: menus, HUD (keeping the exact `Score n Lives n`
  wording the shell mirrors), dialogs with word wrap.
  Drawn text is cleaned of draw-line separators before it
  reaches the shell, and sizes clamp into the shell's
  validated range, so UI text can never inject commands.
- Audio: named music tone loops and effects gated by
  stored music/sfx volume and mute, persisted through the
  reusable save store (`audio_save`/`audio_load`, pick a
  slot the game's own save does not use; denied consent is
  a failure value). Honest limit: the shell's beep gain is
  fixed today, so volume is stored, shown and gates at
  zero/muted; graded loudness needs a shell slice and is
  not claimed.
- Input: remappable bindings (unknown action, empty key
  and already-bound key are failures), swipe direction,
  pinch zoom, and `gamepad_read`, where an absent gamepad
  is a failure value a game falls back from. The shell
  does not yet send gamepad/swipe/pinch events; these
  words are the checked game-side half, host wiring is a
  later shell slice with its APK proof.
- Levels: `level_from_text` parses tile rows plus
  P/E/*/F/C markers into spawns and checkpoint boxes,
  requiring exactly one player spawn; respawn points,
  checkpoint overlap, draw and solidity delegate to the
  game tilemap words.
- Entity-component-lite: `World`/`Actor` records with
  spawn/despawn/get/tag/query/step/hurt/draw systems as
  plain functions, ids assigned deterministically, 256
  actors capped as a failure.
- Pathfinding: breadth-first shortest path over tile
  rows, solid tiles block, 4096-cell cap, no route is a
  failure. Procedural generation: seeded bordered levels
  with a carved corridor so P always reaches F (proven by
  `find_path` in tests), deterministic scatter spawns.
- Dialogue/quests as checked data: unique node ids, one
  target per choice, every target real, checked once at
  `dialogue_new`; quest progress clamped at its goal.
- Accessibility: persisted settings (text scale, reduced
  motion, subtitles, high contrast), reduced-motion amount
  gating, sound-cue subtitles, a colour-blind palette
  checker (red/green side by side refused) and safe
  palette mapping.
- Performance overlay: frame-time average/worst/fps and
  budget check as one text command. It does the
  arithmetic; a measured phone frame rate is still owed
  and not claimed.
- Replay: seed plus recorded inputs, text round-trip,
  checksum over seed and inputs, 10000-input cap.

Caps are failure values or clamps named at the word, in
the ADR 0035/0037 pattern. Determinism: shake offsets,
generated levels, scatter, actor ids and replay checksums
are pure functions of their inputs.

## Proof

`examples/engine.tc` exercises every area without a canvas
and is golden-tested in `every_example_runs_with_expected_output`.
`game_engine_table` covers failure values, caps, text
cleaning, denied save-store access, and the property that
12 seeded generated levels are solvable with contiguous
paths. Emberfall is not the proof game for this slice by
design (see above); the second-genre word game remains
the Phase 5 / 2.0-gate proof that must be built on these
words.
