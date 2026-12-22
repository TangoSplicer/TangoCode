# ADR 0031 — Phase 1 self-hosting spine (1.1.0)
Date: 20 Dec 2026. Status: accepted/verified — v1.1.0 cfaa56f CI green, Jason Termux-verified (147 core), tagged Latest 20 Dec 2026.
Checker in TangoCode tools/checker.tc parity code+span+message 339 cases (29 corpus incl itself, 37 valid,169 invalid,100 soup,depth) vs tango-semantics single-file; module loader not included, Rust checker still runs.
Frontend iterative deep paths: parens/prefix/calls 127 ok 128 TC006 same span Rust; List 127; blocks 100; else-if 200. Remaining frame-bound gaps clean TC006/TC103.
Speed release self-parse fixed input 2.106s -> 0.825s median VM (-61%), runtime call clone fix + frontend optimisations; phone unverified, no switch-over.
Deterministic async scheduler virtual clock, FIFO tasks on await, exact tests; real mode unchanged CLI/shell.
Coverage gate tools/coverage.sh --check + baseline + CI job; measured 90.0 lines/88.45 regions after checker tests, gate passed locally. Branch nightly documented.
