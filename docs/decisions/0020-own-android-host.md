# ADR 0020: Own minimal Android host
Status: accepted by Jason recommendation 17 Dec 2026 (Halt 4).
Evidence: breadcrumb panic in a function that cannot unwind at wry/tao JNI IPC; tap crash 0.89-0.96.
Decision: Android drops wry/tao. Kotlin MainActivity (AppCompatActivity) owns WebView, loadDataWithBaseURL UTF-8, JavascriptInterface Tango.tap -> runOnUiThread -> JNI nativeTap -> evaluateJavascript. Rust externs catch_unwind, session static Mutex, 32MiB stack. jni crate 0.21 (MIT/Apache-2.0, already transitive) Android-only; desktop keeps wry/tao cfg(not android).
Consequences: smaller Android surface, own glue per ADR 0018; desktop/Linux shell still wry; iOS future own host. Signing unchanged.
