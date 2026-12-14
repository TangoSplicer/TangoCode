# Benchmarks

Release build, median-style single runs, 2026-12-14 (build VM x86-64).
Termux/Pixel numbers are the ones that count — record them here.

| Program | Before | After append fix |
|---|---|---|
| fib(25) | 0.46s | — |
| loop 1,000,000 | 1.13s | — |
| text 20,000 | 0.05s | — |
| append 10,000 | 2.20s | 0.012s |
| startup hello | 0.004s | — |

Append fix: lists are shared (Arc) with copy-on-write, and
`items = append(items, x)` grows in place when unshared; aliases
still never change. Run: `tango benchmark`.
