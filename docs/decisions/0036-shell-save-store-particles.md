# ADR 0036 — Shell save store and particles

Date: 22 Dec 2026. Status: implemented locally 1.7.0, not
pushed/tagged; Jason APK proof owed (allow saves, score,
restart app, best still there; deny/revoke stops saves).

## Decision
Save storage is a reusable shell host capability for every
future game, not Emberfall code (Jason, 22 Dec 2026: root +
consent + slots + version + backup first). The shell owns an
app-private root (Android files/saves, desktop
~/.tangocode/saves, TANGO_SAVE_ROOT override), per-game
isolation folders, and a consent file beside (never inside)
each game folder so a game cannot forge consent. Consent
defaults denied, is remembered, and is revocable from the
page (Allow saves / No saves); changing it restarts the
session so it applies immediately. Denied is a failure
value, never a crash. A 1 MiB per-game quota is checked at
grant and session start; per-file caps stay in the sandbox.

`stdlib/game.tc` owns the format: slots 1..8, tango-save-2
with version + checksum, v1 saves still read and upgrade on
next save, previous valid slot kept as .bak and used when
the slot is corrupt/missing, 64-key/16K quota in the words.
Emberfall is first proof: best+score in slot 1, legacy
emberfall-save.txt read once as upgrade path.

Particles are reusable pure values in stdlib/game.tc:
deterministic burst (capped 64), step with gravity, add
capped 128, draw with validated colours. Emberfall bursts
on gem/hurt/win.

## Honest limits
Quota is not enforced per write (driver sandbox caps each
file; shell checks total at grant/start). No export/import,
profiles, settings tables or cloud yet — they layer on this
store. APK persistence is unverified until Jason's restart
check; do not claim it before then.
