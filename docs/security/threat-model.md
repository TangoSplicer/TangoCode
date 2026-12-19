# Threat model (updated 0.107.0, ADR 0026)

Trusted: the user, their programs. Untrusted: programs from
others, future packages, web content in the shell.

Boundaries, tested: `allow files` declaration + user agreement;
file paths plain relative names inside the program folder, no
absolute/drive/UNC/backslash/`..`, no symlink component followed
(0.107.0 — link-out escape found by probe and fixed); read/append
size caps checked before loading/growing; no network/camera
capability; no eval; no FFI; checked arithmetic/indexing; loop
1,000,000, fuel 50,000,000 statements, call depth 256, parser
nesting 128, list/map/text growth caps, module limits; tasks
cancelled at exit; malformed input is a diagnostic, never a
panic (seeded fuzz 0.102.0); Android JNI externs catch unwind
around the whole body, Kotlin null = plain error.

Not claimed: sandboxing untrusted code, side channels.
Residual risks, named honestly: TOCTOU — a local attacker could
swap a checked path for a symlink before open; caps are per
value, not a total heap budget (nested values sum past one cap);
fuel is per run/tap and per task thread, so many tasks amplify
total work; `ask` input is bounded at the host read.
Next: package signing design before any registry.
