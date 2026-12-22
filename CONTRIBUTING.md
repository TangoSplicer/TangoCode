# Contributing to TangoCode

Thanks for looking. TangoCode is a beginner-approachable programming
language: one language from a simple calculator to games and large
applications, with security, speed, and beginner-friendliness held
together. There is no separate beginner dialect.

## Before you contribute: the CLA

Contributions are accepted under the
[Contributor Licence Agreement](CLA.md). In short: you keep your
copyright, and you grant Jason Marsden-Oakley a perpetual, worldwide,
royalty-free licence to use, modify, sublicense, and relicense your
contribution. TangoCode is currently MIT-licensed; future versions
may use other terms around the language.

To agree, include this statement in your pull request description:

> I have read CLA.md and I agree to it for this contribution.

A contribution without that statement will not be merged until it is
added.

## Ground rules

- **Plain words.** Language and CLI words must be simple,
  understandable, and mean what they do. If a word would fit better
  elsewhere, discuss it before adding it.
- **Fixes before new features.** If something is broken, fix it
  before building on top of it.
- **Tests prove it.** New behaviour needs permanent tests, including
  the awkward edge cases. A green check that cannot fail proves
  nothing — never mask a failure to get CI green.
- **Security is not traded for speed.** Programs run sandboxed:
  capabilities such as files need explicit in-program consent
  (`allow files`), and denied consent is a failure value, not a
  crash. Do not weaken bounds on loops, recursion, memory, or fuel.
- **Lean dependencies.** The core crates have zero external
  dependencies. Any new dependency must work on Windows, Linux, and
  Android, or it is rejected.
- **Honest claims.** Say what is implemented, what is partial, and
  what is untested. "Unverified" is an acceptable answer; guessing
  is not.

## Making a change

1. Open an issue or discussion first for anything beyond a small fix,
   so the design can be agreed before code is written. Significant
   decisions are recorded as ADRs in `docs/decisions/`.
2. Keep changes small and runnable. Match the existing style; run
   `cargo fmt` and `cargo clippy -- -D warnings` before pushing.
3. Add or update tests with the change, and update the docs,
   `CHANGELOG.md`, and any affected ADR in the same pull request.
4. Include the CLA statement above in the pull request description.

## Licence

By contributing, you agree to [CLA.md](CLA.md). The project itself
is currently released under the MIT licence — see
[LICENSE](LICENSE).
