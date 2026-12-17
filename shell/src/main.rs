fn main() {
    let page = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "screen.html".into());
    let html = std::fs::read_to_string(&page).unwrap_or_else(|_| "<h1>TangoCode</h1>".into());
    let program_source = std::env::args()
        .nth(2)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    tango_shell::run(html, program_source);
}
