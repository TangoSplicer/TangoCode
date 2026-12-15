# Threat model (15 Dec 2026)
Trusted: the user, their programs. Untrusted: programs from
others, future packages, web content in the shell.
Boundaries: allow files prompt (any path once approved — known
gap, sandbox next), no network/camera capability yet, no eval,
no FFI, checked arithmetic/indexing, loop/call/parser limits,
fuel budget (statement cap), tasks cancelled at exit.
Not claimed: sandboxing untrusted code, side channels.
Next: path sandbox, memory budget, package signing design.
