# ADR 0010: Modules pack

Status: **accepted** by Jason 14 December 2026, recommendations
as drafted: `use`, `public`, flat names first.

## Recommendation

Behind `--experimental modules`:
- `use "helpers.tc"` at top of file loads a local module.
- Module functions/records are private unless marked `public`.
  `public function double(...)`, `public record Person {...}`.
- Public functions require explicit types (already true);
  private functions may later infer (separate decision).
- Import cycles are a diagnostic naming the cycle.
- Paths are relative to the importing file; no network,
  no package registry (later pack).
- CLI/runtime resolve modules from the filesystem through
  the Host boundary; semantics sees one merged program with
  visibility checks.

## Open points

1. Word: `use` (recommended) vs `import` vs `load`.
2. Visibility word: `public` (recommended) vs `share`.
3. Namespacing: flat (recommended first) vs `helpers.double`.
