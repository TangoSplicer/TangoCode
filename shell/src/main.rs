fn main() {
    let page = std::env::args().nth(1);
    let html = page
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(tango_shell::emberfall_html);
    let program_source = std::env::args()
        .nth(2)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(|| tango_shell::EMBERFALL_SOURCE.to_string());
    tango_shell::run(html, program_source);
}
