# ADR 0012: Async pack (experimental)

Status: accepted 2026-12-14 (Jason: start/stop words; recommendations
for the rest; core principles secure, speed, stability)

Behind `--experimental async`:
- `prepare f(args)` builds an unstarted task, arguments evaluated now.
- `start task` schedules it; `await task` waits, never implicitly
  starts (never-started is a failure Result). `stop task` cancels
  cooperatively at wait/statement checkpoints.
- `await` returns `Result<T, Text>`: stopped/failed/never-started/
  already-awaited are failure values, not crashes. Single-use result.
- `wait(seconds(3))` / `wait(milliseconds(500))`: explicit Duration,
  like Angle. No bare-number waits.
- Tasks still running at program exit are stopped.
- Implementation: one thread per started task over shared globals;
  semantics are cooperative-cancellation, no data-race surface in
  the language (values are copied, globals locked).
- `when` events deferred to iteration 2.
