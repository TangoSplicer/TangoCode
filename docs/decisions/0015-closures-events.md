# ADR 0015: Closures and when events

Status: accepted 2026-12-14 (Jason: "Do events closures together").
- Closure: `define double = function(x: Int) -> Int { x * 2 }`,
  captures surrounding values, callable by name, passed to
  `map`/`filter`.
- Events: `when every(seconds(1)) { ... }` repeats,
  `when after(seconds(5)) { ... }` once. Returns a subscription
  stopped with `stop`; program exit stops all. Sequential per
  subscription; handler fault ends that subscription.
