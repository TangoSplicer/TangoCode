# ADR 0042 — Live consent gate, signing assert, load cache (1.13.0)

Status: accepted 25 Dec 2026; 1.13.0 signing assert failed on a
fingerprint transcription error (see correction in decision 3),
corrected in 1.13.1 local, not pushed/tagged.
Jason ordered the deep-dive fixes now; deep dive:
`tangocode-reference/reviews/2026-12-25-comprehensive-deep-dive.md`
(workspace record), roadmap section "Deep dive 25 Dec 2026".

## Decisions
1. Popup: `reset_game()` clears `show_panel` both games;
   Emberfall Start also resets from title. Permanent test.
2. Consent/delete never restart the session. The driver
   holds a live `FileGate` (allow + root) checked at every
   file operation; `Session::set_file_access` toggles it.
   Bundle allow-files bit now means only "program declares
   `allow files`"; host gate is authoritative, undeclared
   programs are denied before any host file operation
   (closes bundle-mode recheck gap). Deny/delete close the
   gate first. Program reloads save data in place via
   `consent-applied:allow/deny` / `data-deleted` taps.
   Recovery start only for missing/poisoned session.
   Rationale: consent-restart peak is the device save-crash
   suspect; no more hypothesis slices without breadcrumb
   evidence if it recurs.
3. CI signing assert: known cert fingerprint
   8c9814f214a350526d363b093ea5ffd2b5d5ee77e86f9c36634a9315e8fb500c
   (corrected 1.13.1: the 1.13.0 expected value
   8c9814f2550f2bfe0ccb7f6de37dfeae0a0d8ce5b6a7e83ce1c1e3b8eb8afb50
   was transcribed wrongly after the 8c9814f2 prefix; both are
   64 hex chars. CI now also asserts exactly 64 lowercase hex
   chars for expected and actual, naming lengths on failure),
   package per game, versionCode equals Gradle and above
   11300 (1.13.1; was 11200 in 1.13.0); no TANGO_* secrets fails loud (ephemeral fallback
   shipped green and broke update-over). If Jason's install
   carries a different cert, one uninstall may still be
   needed — say plainly, do not claim update-over until
   Jason installs over.
4. Load cache: embedded runtime.tc parse+check cached
   (OnceLock, existing) and prewarmed from Android onCreate
   (`nativePrewarm`) overlapping the loading page; consent
   no longer pays a second load. Startup budget measured in
   docs/benchmarks.md. Game lex/parse/check meta cost remains
   (Phase 6 snapshot/bytecode); phone load unverified.

## Consequences
Save state/scene survive Allow/No/Delete. Revocation is
immediate at the gate. CI can go red on cert drift — that
is the point. Startup still seconds-scale on device until
Phase 6; do not claim fast load.
