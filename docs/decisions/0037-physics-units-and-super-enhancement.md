# ADR 0037 — Physics units and the super-enhancement

Date: 23 Dec 2026. Status: implemented locally 1.8.0, not
pushed/tagged; Jason Termux + APK proof owed (Emberfall
hill/lift/checkpoint, speed no worse).

## Decision

Physics quantities are distinct stdlib record types in
`stdlib/physics.tc` — `Length`, `Mass`, `Speed`,
`Acceleration`, `Force`, `Energy` — built only through
plain constructor words (`metres`, `centimetres`,
`kilometres`, `kilograms`, `grams`,
`metres_per_second`, `kilometres_per_hour`, `newtons`,
`joules`) and read back through `in_metres` and friends.
The checker therefore refuses to mix them: a `Mass`
cannot be passed where a `Length` belongs, and there is
no silent conversion, the same spirit as the language
`Angle`/`Duration` types. Derived quantities are words,
not operators: `speed_from`, `distance_from`,
`force_from`, `weight`, `kinetic_energy`,
`potential_energy`, each refusing impossible inputs
(negative mass, zero time) as a failure value.

Honest limits: these are stdlib records, not language
types, so the record literal form
(`physics.Length { metres: ... }`) remains writable —
it is still named, checked and unmixable, but the
constructor words are the taught route. `Duration` has
no numeric accessor yet, so time spans in physics words
are `Float64` seconds named `step_seconds`; giving
`Duration` an accessor is a language change for its own
slice, not smuggled in here. Values are `Float64`, so
unit arithmetic is fast and approximate, never exact
Decimal; money-style exactness does not apply to motion.

## The super-enhancement (Jason, 22 Dec 2026)

Reusable words, fully in TangoCode, in two layers:

- `stdlib/physics.tc` (Float64, precise): materials
  (friction + restitution, combined on contact), slopes
  (height, gradient, normal, slide acceleration, resting
  contact), raycasts (rect, segment/slope, nearest of
  rects/circles with index and normal), triggers
  (entered edge, one-shot latch), moving platforms
  (position a pure function of tick, rider carry), rigid
  disc bodies (force/torque step, off-centre impulse and
  spin, disc inertia, momentum, energy, disc-disc
  collision with restitution and clamped friction impulse,
  floor contact that settles), spatial-hash broad-phase
  candidate pairs, and a deterministic world step with a
  replay checksum (state quantised to thousandths).
  Joints/springs: springs already exist
  (`spring_force`); joints wait for measured demand, as
  the roadmap allowed.
- `stdlib/game.tc` (whole-pixel Int, cheap per frame):
  slope top/draw, moving platform at/delta/carry/riding,
  triggers, pixel-step ray box, slide/bounce velocity,
  broad-phase pairs and a state checksum. Emberfall uses
  these, guarded by x-range, because Jason reported low
  fps and the Float64 module must not be imported into
  the game loop. Emberfall's level now has a slope hill,
  a patrolling platform and a one-shot checkpoint
  trigger as the proof.

Caps are failures, never silent truncation: 128 bodies
per world, 512 broad-phase shapes, 16384 candidate
pairs, 10000 replay steps, raycast lists cast against
the first 1024 shapes (documented at the word).

## Determinism

Fixed step in, same state out: platform position is a
function of tick, broad-phase pairs are found scanning
once in list order, collisions resolve in pair order,
and `replay_checksum`/`state_checksum` reduce a state to
one number a recording can be checked against. No
hidden random state anywhere in either module.
