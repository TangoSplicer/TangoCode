# Android host (Gradle/WryActivity)
Minimal Gradle host for wry shell. CI builds Rust cdylib, copies
libtango_shell.so to app/src/main/jniLibs/arm64-v8a, generates
WryActivity Kotlin via wry build env vars, then assembleDebug.
Status: scaffold; WryActivity generation + bindings next slice.
