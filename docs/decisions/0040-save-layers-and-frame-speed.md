# ADR 0040 — Save-store layers and frame speed

Status: accepted, implemented 1.11.0 local, device test owed.
Date: 24 December 2026.

Jason 24 Dec 2026: Wordfall 1.10.2 works and speed is
better, but a letter reaching the bottom without a catch
crashes. Permission to continue to asset management with
fps "tremendous", docs/Memory Room continuously, the
visible/testable rule, one game per APK, fixes first.

## Miss crash root causes (two, both reproduced locally)

1. A final `if/else` whose branches end in expressions
   was accepted by the checker but gave Unit at runtime
   (`rt_exec_body` only took a final expression statement;
   the Rust bootstrap had the same gap). Wordfall's
   `needed_letter`/`spelled` ended that way, so the
   falling letter became `()`. Fixed in both runtimes,
   with table tests (named, else-if chain, closure).
2. The lives bar `lives * 100 / 3` is Decimal (66.66...),
   so after the first miss the whole draw line failed
   shell validation and the canvas froze — the visible
   "crash". Whole pixels only in draw commands.

## Save-store layers

Reusable words in `stdlib/game.tc` (`SaveData`, top-5
`top_scores`, profile name packed base-37 into one whole
number, `save_data_code`/`save_data_from_code` export/
import text with a check number, slot load/save of the
whole record, legacy best-only saves upgrade). Both
games show them visibly: shell buttons Sound on/off,
Scores, Export, Save name, Import code, Delete my data
(two-tap confirm, shell-intercepted like consent, removes
the game's folder and consent, restarts denied). Export
mirrors the code into the page input for copying. Denied
consent is a plain failure message, never fatal. Each
game keeps its own folder/consent; one game per APK.

## Frame speed

Measured with the shell frame-cost probe (frame:33 taps,
release, stripped probe; GTK absent locally). Before:
Wordfall 76-132 ms/frame, Emberfall 388-436 ms/frame.
Changes: cached word/HUD/panel/background segments,
inlined frame-path arithmetic and sprites in both games
(reusable words remain for other games), particle draw
inlined and bursts trimmed, save checksum alphabet split
once with early break, small-int interning in
`tools/runtime.tc`, shell draw-diff (identical frame is
ack-only) and a host-measured FPS line on the page
("Game frame Nms - about M fps", canvas paint excluded,
stated as such). After: Wordfall 22-26 ms/frame, Emberfall 74-95 ms/frame (docs/benchmarks.md).
Phone fps remains unverified until Jason's device test;
the FPS line is how he can read it off the device.

Deferred: asset management (sprites/audio assets) is
Phase 8; this batch took the save-store layers item from
Phase 5 plus the speed pass Jason asked for.

Jason decisions 24 Dec 2026 recorded here: breadcrumbs
keep permanently (the keep/remove open is closed), and
Memory Room phone overlap is fixed, verified by Jason
(that open is closed too).
