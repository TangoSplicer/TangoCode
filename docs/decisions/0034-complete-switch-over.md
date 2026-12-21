# ADR 0034 — Complete switch-over: TangoCode runs programs

Date: 21 Dec 2026. Jason: shift Phase 4 onwards later and
complete the switch-over now; full testing suite.

## Decision

User programs are parsed, checked and executed by TangoCode
code: `tools/runtime.tc` (lexer, parser, checker and interpreter
in one embedded program) is the runtime. Every public entry
point — `tango run`, `tango check`, the CLI paths that run user
programs, `run_source`/`check_source` and their loader and
deterministic variants, `run_tap`, and shell `Session`
(calculator and Breakout) — goes through the driver in
`crates/tango-runtime/src/driver.rs`. There is no Rust fallback
that runs a user program.

Rust is the thin host and bootstrap, and does not reach zero
(ADR 0013): the bootstrap interpreter executes the embedded
TangoCode runtime and the embedded TangoCode tools
(format/test/CLI wording). The host keeps process, filesystem
and terminal edges; module-source supply (embedded stdlib plus
the loader); the `allow files` consent flag, sandbox and size
caps with their exact failure messages; user `ask` forwarding;
timers and threads behind async; and the shell/WebView/JNI/
signing boundary, including draw-command validation.

## Protocol

The host runs `runtime.tc` once per program or session and
speaks a length-prefixed protocol over `ask`/`show`: a bundle
(mode check/run/session, deterministic flag, consent flag, main
path and source), on-demand module supply, framed user output,
structured error frames (code, line, column, file, message)
that the host renders with caret, hint and exit code, user-ask
and file forwarding, and a session tap loop. Malformed frames,
missing completion, or a bootstrap diagnostic become TC109
internal errors; user output cannot spoof a frame. Standalone
`runtime.tc` file-path mode keeps its old unframed behaviour.

## Completeness

The TangoCode runtime covers the whole supported language:
modules with privacy, namespaces, diamond dedupe and per-file
diagnostic attribution; Float64/Angle/Duration and the maths
builtins; host `ask` and files; async `prepare/start/stop/
await` and `when every/after`; session taps. No `TC109`
unsupported-feature paths remain. Interpreted caps match the
Rust-era limits (fuel, loop, depth, list/map, text); host
limits for the embedded runtime are scaled so they do not bind
first, and hitting an outer backstop surfaces as TC109, never
as the user's error.

## Honest limits

- Meta-circular speed is the cost: startup and execution are
  far slower than the Rust interpreter was (measured in the
  1.4.0 records; Breakout frames and everyday check are the
  visible cases). Bytecode/native work stays gated on measured
  demand in the later phases.
- Real-mode async is cooperative on one thread (tasks progress
  at pump points; `when` firings can coalesce while the main
  program is busy) because interpreted executions share
  globals. Deterministic mode is exact.
- Text cap counts characters, not bytes; value nesting is
  capped at 256; the aggregate retained-heap guard is
  approximate. Float64 overflow guard is slightly conservative
  at the top of the range.
- Session watchdog: a tap that makes no progress for the
  stated window poisons the session; reset recovers. Run/check
  has no wall-clock watchdog (legitimate `ask`/`wait`).
