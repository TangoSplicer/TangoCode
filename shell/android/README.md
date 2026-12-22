# Android host (own Kotlin WebView host, ADR 0020)

Own host since 0.97.0: Kotlin `MainActivity : AppCompatActivity`
owns a WebView (`loadDataWithBaseURL`, utf-8), taps go
`Tango.tap(label)` -> single background worker -> JNI
`nativeStart`/`nativeTap` -> `evaluateJavascript`. No wry/tao on
Android (desktop shell still uses them). Bundled app is Emberfall
(`apps/emberfall/screen.tc`, since 1.5.0); Breakout/calculator
sources remain as regression fixtures.

CI builds the Rust cdylib in release, copies
`libtango_shell.so` to `app/src/main/jniLibs/arm64-v8a`, then runs
Gradle `assembleDebug` and uploads `tangocode-shell-debug-apk`.
That debug build type containing the release .so is the proven
shipped route. The Gradle release build type is not built in CI
(untested; CI #603 failed exit 2 when the pushed workflow called
the release task at head 692da86, 22 Dec 2026) — shipping it
needs its own slice plus device proof. A workflow guard fails CI
if the release task reappears in ci.yml.

## Signing — consistent certificate via CI secrets (0.94.0)

Android identifies an app by package name (`uk.tangocode.shell`)
plus signing certificate. Same package, different certificate =
the install is refused as an update
(`INSTALL_FAILED_UPDATE_INCOMPATIBLE` / "app not installed").

CI now supports one consistent certificate:

- **All four secrets set** (below): CI decodes the keystore to a
  runner temp file (never committed, deleted with the runner),
  Gradle signs with it via environment variables, and the log
  prints the certificate (`apksigner verify --print-certs`).
  Builds then update over each other — no uninstall needed.
- **No secrets set**: CI logs a loud `SIGNING:` warning and falls
  back to a debug keystore generated on the runner, which is a
  different certificate every run. Uninstall the old tango-shell
  first, then install fresh (uninstalling removes app data).
- **Some but not all secrets set**: CI fails on purpose rather
  than silently falling back.

A green CI run proves the APK built and was uploaded. It does
not prove it updates, installs, or opens — those are separate
claims, proven only on the phone.

Since 1.4.1 CI builds the native library with
`cargo apk build --lib --release` (a debug .so made taps take
seconds). cargo-apk's release profile refuses to build without
a signing key, but its APK is intermediate only and discarded —
only `libtango_shell.so` is copied into the Gradle APK. CI
therefore generates a throwaway keystore on the runner for
cargo-apk (`CARGO_APK_RELEASE_KEYSTORE` /
`CARGO_APK_RELEASE_KEYSTORE_PASSWORD`). That throwaway key never
signs the shipped APK: Gradle signing above (secrets, or the
ephemeral-debug fallback) is unchanged, and the log prints the
shipped APK's certificate for checking.

### Jason's one-time steps: create the keystore and add the secrets

You create and guard this key. If you lose it, no future build
can update over installs signed with it — back it up offline and
keep the passwords in your password manager. Never commit the
keystore, its base64 form, or the passwords to the repo
(`.gitignore` blocks `*.keystore`, `*.jks`, `key.properties`).

1. Install a JDK so `keytool` exists (any JDK 17+; on Termux,
   `pkg install openjdk-17` provides it). Keep the keystore
   **outside** the repo folder.
2. Create the keystore (choose strong passwords when prompted;
   the key password can be the same as the store password):

   ```bash
   keytool -genkeypair -v -keystore tango-release.keystore \
     -alias tango -keyalg RSA -keysize 2048 -validity 10000
   ```

   Answer the name/organisation prompts (anything sensible;
   they end up in the certificate). This creates
   `tango-release.keystore` with key alias `tango`.
3. Base64-encode it to one line (Termux/Linux):

   ```bash
   base64 -w0 tango-release.keystore > tango-release.keystore.b64
   ```

4. On GitHub: repo **TangoSplicer/TangoCode → Settings →
   Secrets and variables → Actions → New repository secret**.
   Add exactly these four secrets:

   | Secret name | Value |
   |---|---|
   | `TANGO_KEYSTORE_BASE64` | contents of `tango-release.keystore.b64` |
   | `TANGO_KEYSTORE_PASSWORD` | keystore password from step 2 |
   | `TANGO_KEY_ALIAS` | `tango` |
   | `TANGO_KEY_PASSWORD` | key password from step 2 |

5. Delete `tango-release.keystore.b64` once the secret is saved;
   keep `tango-release.keystore` itself backed up offline.
6. Push (or re-run CI) and check the android-apk log: it should
   say `SIGNING: consistent keystore from secrets` and print the
   certificate. The **first** consistently-signed build will not
   update over the old ephemeral-debug installs — uninstall once,
   install it, and every later build updates in place.
