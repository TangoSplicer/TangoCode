# ADR 0006: Windows, Linux and Android buildable from the start

Status: **accepted** by Jason 14 December 2026. Jason: prefers
developing on Android, wants Windows, Linux and Android all
able to be built from the get-go, foundation in place early,
and asked for advice if against.

## Advice

Agree with the foundation, advise against building three
finished app platforms now. The distinction matters:

- **Buildable from the start (do now):** the compiler/runtime
  compiles and tests on Windows x86-64, Linux x86-64/ARM64
  and Android (Termux today; Android target check in CI).
  Core crates stay OS-agnostic; every OS behaviour goes
  behind the host boundary; every dependency must support
  all three or be rejected; CI proves it on every push.
  This is cheap now and expensive to retrofit.
- **Finished apps on all three now (do not):** Android APK
  packaging/signing/store rules, Windows installer/signing,
  Linux packaging, and three UI hosts would consume the
  project before the language can write a calculator.
  Packaging is stage-gated to proof apps (ADR 0003), but the
  doors are kept open by the foundation rules above.

## Current state, honestly

- Windows x86-64: CI-proven since slice 2a.
- Linux x86-64 + ARM64: CI-proven since Work order 1.
- Android: proven on Jason's Pixel 8 in Termux every slice
  (aarch64-linux-android). Not yet proven: building an
  installable Android app, or CI building the Android
  target. The runtime is a library plus CLI; an Android host
  would embed the library.

## Decision (if accepted)

1. Three first-class build targets: Windows x86-64, Linux
   x86-64/ARM64, Android ARM64. Development stays
   Android/Termux-first.
2. Add an Android target compile check to CI
   (`aarch64-linux-android`, library crates) so Android
   breakage is caught on push, not on Jason's phone.
3. Portability rules from ADR 0004 apply to all three: no
   `std::os` in core, no path/line-ending assumptions,
   host trait is the only OS boundary, future UI/game host
   must run on all three.
4. App packaging (APK, Windows installer, Linux packages)
   arrives with proof apps, in Android-first order, and
   each packaging step must not fork the language or core.
5. Claims discipline: "builds for Android" means CI target
   check plus Termux device runs until an APK exists; say
   exactly that.
