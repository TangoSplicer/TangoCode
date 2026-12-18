# ADR 0023: Modules minimum for 1.0 — public define, opt-in namespace

Status: **implemented 0.104.0** (stability phase, ADR 0022;
roadmap Must: module story). Device/CI proof owed at writing.

## Decision

1. **Public constants:** a module may contain `define` at top
   level. `public define limit = 10` is exported like a public
   function/record; a plain `define` is private to the module
   (renamed internally, unreachable from importers). Constants
   are immutable (`define` rule, TC202 on assignment), evaluated
   once in file order when the module loads. `public change` is
   not a thing: shared mutable module state stays out of 1.0.
2. **Opt-in namespace:** `use "helpers.tc" as helpers` puts every
   public name behind the namespace: `helpers.double(...)`,
   `helpers.limit`, `helpers.Person { ... }`, type
   `helpers.Person`, pattern `helpers.Person { age: years }`.
   Plain `use "helpers.tc"` keeps today's flat names, so existing
   code does not break. `use stdlib text as words` renames a
   stdlib namespace the same way. The same file under two
   namespaces is two separate copies; same file + same namespace
   (or flat) merges once (diamond rule unchanged).
3. **No re-export:** a module's own `use ... as h` names stay
   private to it; importers cannot reach `h.limit` through it.
   Parent-directory imports (`use "../helpers.tc"`) already
   resolved beside the importing file and are now tested.
4. **Clashes:** a flat public constant clashing with another
   top-level name is TC222, same as functions/records.
   Namespacing is the escape hatch when two modules want the
   same public name.
5. **Shadowing:** a local parameter/define with the same spelling
   as a module name (or namespace) wins inside its scope;
   renaming is scope-aware.

Packages/registry/versioning and re-export syntax stay after 1.0
(roadmap parked list); this is the minimum a large multi-module
app needs: constants, collision avoidance, privacy.

## Four tests (ADR 0003)

- Beginner: `public define`, `as` — plain English words, no new
  symbols; flat use unchanged for small programs.
- Scale: namespaces end flat-name collisions in large apps;
  constants stop magic numbers being copied between files.
- Security: private defines are unreachable, no shared mutable
  state, no re-export leak.
- Speed: load-time renaming only; zero dependencies.
