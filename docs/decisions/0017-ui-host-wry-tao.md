# ADR 0017: UI host — wry + tao shell
Accepted 14 Dec 2026 (Jason chose wry+tao over full Tauri/custom/Flutter).
MIT-clean. TangoCode screen words render HTML in a thin Rust shell (wry web-view,
tao window) on Windows/Linux/Android. Shell is a separate crate so the language
core stays zero-dependency and Termux-buildable; shell builds where web-view
libraries exist. Bridge: page events -> TangoCode closures; allow screen permission.
Games later via canvas in same shell, then custom renderer if measured.
