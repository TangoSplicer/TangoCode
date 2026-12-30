# ADR 0043 — Update-over standard and startup snapshot (1.14.0)

Status: accepted, local 30 Dec 2026, not pushed/tagged.
Jason device test owed.

## Context

Jason on 1.13.1 (30 Dec 2026): Wordfall will not update
over, Emberfall ok; Wordfall start 11s, Emberfall 13s;
both show the saves allowed/not banner, no save crash
reported. He asked to standardise and note how the apps
update over, and startup speed increased tremendously.

Measured on the build VM (release): `tango check`
Wordfall 7.7s, Emberfall 8.2s; `use stdlib game` alone
6.1s. Session start from source: Wordfall 8.5s, Emberfall
9.1s. The meta-circular lex/parse/check of game + stdlib
game.tc is the load screen.

## Decision

1. Update-over standard in `docs/update-over.md`: package
   per game (`uk.tangocode.shell`,
   `uk.tangocode.shell.wordfall`), one signing certificate
   (fingerprint recorded there), versionCode
   `major*10000+minor*100+patch` strictly rising, never
   change package or key, CI asserts all three per APK
   before upload, floor raised each release. An installed
   copy carrying a different certificate needs one
   uninstall (export code first); nothing else can fix it.
2. Startup snapshot: `snapshot_source` load+checks a
   trusted bundled program once and returns its checked
   AST (`TANGO-SNAPSHOT-1`, declares flag, file paths,
   length-prefixed AST). Both games ship
   `apps/<game>/screen.snapshot`; the shell starts them
   with `Session::start_snapshot`, skipping lex/parse/
   check at launch. User programs always start from
   source and are checked — snapshots are not a user
   feature and carry no trust beyond the bundled source.
3. Drift guard: a permanent test asserts each shipped
   snapshot equals a fresh snapshot of its source and
   starts + draws. Regenerate after game/stdlib changes
   with the ignored `regenerate_game_snapshots` test.
   Malformed snapshots fail TC109 (bounded table test).
4. Kotlin starts the native session before WebView setup
   so snapshot start overlaps page creation; prewarm
   (runtime.tc parse+check, Rust side) stays in onCreate.

## Measured

VM release session start: Wordfall 8.486s source ->
1.583s snapshot; Emberfall 9.085s -> 1.955s. Remaining
cost is runtime.tc top-level execution, rt_init over the
AST, game top level and first draw. Phone start time is
unverified until Jason measures it; 11s/13s should fall
roughly fivefold if the VM ratio holds.

## Consequences

- Snapshot files are generated artefacts in the repo
  (170KB Wordfall, 194KB Emberfall); the equality test
  pays the full check in CI so the phone does not.
- A game/stdlib edit without regenerating fails CI by
  name instead of shipping a stale game.
- Bytecode/snapshot for user programs remains Phase 6;
  this slice does not change language semantics.
