# ADR 0046 — Stress mode, Orbitfall top boundary, bytecode blocks (1.17.0)

Status: local, not pushed/tagged. Jason 1.16.1 device
results 1 Jan 2027: Termux all exact; Emberfall
install-over 2s, FPS better, "let's stress test";
saves all passed; Wordfall install-over 2/3s,
catch/miss/game over, slight FPS drop on catch, saves
passed; Orbitfall install-over 3s, controls/FPS good,
balls out through the top line, saves passed; no
other issues.

## Decisions

- Orbitfall ceiling is depth-aware: projected top edge
  `300-(py-2)*220/z-220/z` must stay below the arena
  top, so `py <= 1+222*z/220` (capped 14). A flat
  ceiling escaped near the camera. Shell mash test now
  asserts whole circles inside the arena, not centres.
- Visible stress mode in every game (shell Stress test
  button): Emberfall 60 sparks + 12 goblins, Wordfall
  48 extra letters, Orbitfall 24 extra spheres,
  stepped and drawn every frame, FPS line read by
  Jason on device. Stress is a test surface, not a
  gameplay mode; it never touches score/saves.
- Wordfall catch path: particles are a flat 64-slot
  ring written in place. No record rebuild or list
  append on the catch frame or any step (the slight
  catch FPS drop Jason felt).
- Phase 6 bytecode expands from expressions to blocks:
  `bytecode.compile_block` / `run_block` compile
  define/change/assign, if/else, while and a final
  value to the same measured VM, same caps/failures.
  Still a subset: no functions/lists/records/floats,
  not a production compiler, triple-copy dedupe of
  frontend/checker/runtime remains open (stale headers
  claiming Rust runs programs corrected).

versionCode 11700, CI floor above 11601.
