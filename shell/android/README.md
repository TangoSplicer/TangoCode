# Android host (Gradle/WryActivity)

Gradle host for the wry shell. CI builds the Rust cdylib, copies
`libtango_shell.so` to `app/src/main/jniLibs/arm64-v8a`, generates
the WryActivity Kotlin via the `WRY_ANDROID_*` env vars, then runs
`assembleDebug` and uploads `tangocode-shell-debug-apk`.

Launcher activity is `MainActivity : WryActivity()` — wry generates WryActivity as abstract, so launching it directly closes instantly (0.88.0 defect, fixed 0.89.0).

Since 0.88.0 the app is the bundled calculator, not a placeholder:
`start_app` in `shell/src/lib.rs` embeds
`apps/calculator/screen.tc` with `include_str!` and shows a
matching keypad page (C, digits, `+ - * /`, `.`, `=`). Taps post
`tap:<label>` over the wry IPC bridge and route to the program's
`on_tap` through the persistent interpreter Session, so display
state survives between taps and `=` evaluates in TangoCode.

Known limit: re-render is still show-based. `on_tap` shows the
display/result as a line of text (stdout/logcat); the page heading
does not update yet. Wiring Session output back into the WebView
is the next shell slice.

## Signing — read before installing over an old build

`assembleDebug` signs with a **debug keystore that Gradle
generates on the machine doing the build**. In CI that machine is
a fresh runner every time, so **each CI APK is signed with a
different certificate**, and it also differs from the earlier
cargo-apk-era builds.

Android identifies an app by package name (`uk.tangocode.shell`)
plus signing certificate. Same package, different certificate =
the install is refused as an update
(`INSTALL_FAILED_UPDATE_INCOMPATIBLE` / "app not installed" style
errors). That is a signing-identity defect, not user error.

Until this is fixed:

- **Uninstall the old tango-shell first, then install fresh.**
  Uninstalling removes the app's data.
- A green CI run proves the APK built and was uploaded. It does
  not prove it updates, installs, or opens — those are separate
  claims, proven only on the phone.

The fix, when Jason decides: one consistent keystore — either a
debug keystore stored as a CI secret (base64 keystore + passwords
in GitHub Actions secrets, decoded at build time, signing config
reading them from the environment) or Jason's own release keystore
created and guarded by him, with the same secret-based wiring.
**No keystore, key, or password is ever committed to this repo**
(`.gitignore` blocks `*.keystore`, `*.jks`, `key.properties`).
A release-signed build will also not update over a debug-signed
install; the switch needs one final uninstall.
