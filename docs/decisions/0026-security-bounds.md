# ADR 0026 — Security bounds stated (0.107.0)

Status: accepted for 1.0 Must security item.

Bounds, each tested: loop 1,000,000 (TC102), fuel 50,000,000
statements per run/tap (TC102), call depth 256 (TC103), parser
nesting 128 (TC006), list/map 1,000,000 items and text
10,000,000 bytes per value (TC108), modules 100/depth 32 (TC225).
These are growth guards, not a total heap budget: nested values
can sum past one cap. That limitation is stated, not hidden.

Files: only after `allow files` + user agreement. Paths are
plain relative names/subfolders inside the program's folder.
Absolute, drive, UNC, backslash and `..` forms are refused, and
no symlink component is followed — before 0.107.0 a link inside
the folder pointing out escaped the sandbox (found by probe,
fixed same slice). Reads refuse files over the text cap by size
before loading; appends refuse to grow past it. Denied/refused
access is a plain failure value, never a crash.

JNI: both Android externs catch unwind around the whole body
(including string conversion); Kotlin treats a null return as
the plain error surface. Never panic across JNI.

Not claimed: sandboxing untrusted code. Residual risks named in
docs/security/threat-model.md (TOCTOU path swap, total heap,
per-task fuel amplification, side channels).
