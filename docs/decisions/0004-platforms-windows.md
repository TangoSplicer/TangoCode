# ADR 0004: Platforms — Windows is a first-class target

Date: 14 December 2026
Status: accepted. Proposed by Muse and agreed by Jason on 14 December 2026 ("Yes: Windows first-class, add to CI with 2a").
Context: Jason asked, before slice 2a, whether TangoCode is
also being built for use on Windows. Until now the agreed
targets were Linux desktop (x86-64 + ARM64, CI-verified),
Termux/Android development, Android apps later, and "other
platforms later" from the v0.2 guide. Windows was not
explicitly included or excluded.

## Assessment

- The current code is portable in principle: standard-library
  Rust only, zero dependencies, no OS-specific APIs
  (verified by inspection 14 December 2026). But Windows is
  **unproven**: CI runs only `ubuntu-24.04` and
  `ubuntu-24.04-arm`, and the CI example step uses bash
  syntax that would fail under the Windows runner's default
  PowerShell.
- Under ADR 0003 (simple to mammoth, game design, security /
  speed / beginner-friendliness), excluding Windows would be
  a strategic error: most beginners, most desktop users and
  most game players are on Windows. A language that cannot
  run there cannot reach the audience its vision describes.
- Cost of including Windows now is small; cost of retrofitting
  later (path handling, line endings, terminal behaviour,
  host/UI choices made Linux-only) is large. This is exactly
  a "door kept open cheaply now" case.

## Decision

1. **Windows x86-64 is a first-class desktop target**
   alongside Linux x86-64 and ARM64, effective from the next
   push: CI matrix gains `windows-latest`, and the example
   step pins `shell: bash` so it runs identically everywhere.
2. **Windows ARM64 and macOS** are doors kept open (portable
   code, no platform assumptions in semantics), added to CI
   when a proof application or user demand justifies it.
   No claim of support until CI proves it.
3. **Portability rules for all future code:**
   - Core crates (`tango-syntax`, `tango-semantics`,
     `tango-runtime`) stay OS-agnostic: no `std::os`, no
     path-separator or line-ending assumptions. The lexer
     treats `\r\n` and `\n` identically.
   - OS-specific behaviour lives only in host crates behind
     the host abstraction (ADR 0003): terminal, desktop,
     Android, game.
   - The future UI/game host must be cross-platform
     (Windows/Linux/Android at minimum); a Linux-only host
     choice is rejected by this ADR.
   - File paths in diagnostics and capabilities use host
     conventions at the host boundary, never baked into
     language semantics.
4. **Development stays Termux-first** for Jason; Windows
   support is proven by CI, not by changing how he works.
   Installers/packaging (`.exe`/MSI, signing) are a later
   distribution decision, not part of this ADR.
5. Claims discipline: TangoCode may be described as running
   on Windows only after the Windows CI job is green; until
   then it is "designed to, unproven".

## Consequences

- Slice 2a push includes the CI change; its report includes
  the Windows job result alongside Linux and Termux.
- Benchmarks/speed evidence (ADR 0003 speed test) eventually
  cover Windows as well as Termux/Linux.
- The calculator's UI host choice is constrained to
  cross-platform options from the start.
