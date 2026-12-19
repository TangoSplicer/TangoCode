//! Shared shell run logic for desktop and Android hosts.
#[cfg(not(target_os = "android"))]
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
#[cfg(not(target_os = "android"))]
use wry::WebViewBuilder;

/// The bundled calculator program, embedded at compile time so a
/// fresh Android install has a real TangoCode program to run —
/// no files need to exist on the phone first. This is the same
/// source the runtime tests tap through a Session.
pub const CALCULATOR_SOURCE: &str = include_str!("../../apps/calculator/screen.tc");
pub const BREAKOUT_SOURCE: &str = include_str!("../../apps/breakout/screen.tc");

/// Keypad labels in the same order as `apps/calculator/screen.tc`.
pub const CALCULATOR_BUTTONS: [&str; 17] = [
    "C", "/", "*", "-", "7", "8", "9", "+", "4", "5", "6", "=", "1", "2", "3", ".", "0",
];

/// The calculator page, matching what `screen.tc` generates with
/// the screen stdlib (`screen.page` + `screen.heading("0")` +
/// one `screen.button` per label + the scientific paragraph).
/// It is built here because the program's own page generation
/// writes `calculator.html` to a file, and a fresh install has
/// no file to read back. Labels are fixed constants, so no
/// escaping is needed; user text never reaches this page.
// Android wry loads this via WebView.loadData(html, "text/html", null),
// which URL-decodes the data: a '#' or '%' in the HTML truncates or
// corrupts the page (0.90 added a '#display' CSS selector and every
// build since loaded blank; 0.89 had no '#' and rendered). Keep this
// page free of '#' and '%' characters. Tests assert it.
pub fn calculator_html() -> String {
    calculator_html_with_status("shell ready")
}

/// Calculator page with a given status line. The status is
/// sanitised (see `sanitise_breadcrumb`) so a previous run's
/// breadcrumb can never put '#'/'%' or markup into the page.
pub fn calculator_html_with_status(status: &str) -> String {
    let status = sanitise_breadcrumb(status);
    let mut buttons = String::new();
    for label in CALCULATOR_BUTTONS {
        let class = if label == "0" { " class=wide" } else { "" };
        buttons.push_str(&format!(
            "<button{class} onclick=\"window.Tango?Tango.tap('{label}'):(window.ipc&&window.ipc.postMessage('tap:{label}'))\">{label}</button>"
        ));
    }
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Calculator</title>\
         <style>body{{font-family:sans-serif;margin:1rem}}.display{{font-size:2.5rem;min-height:3rem;word-break:break-all}}.status{{color:gray}}.keypad{{display:grid;grid-template-columns:repeat(4,1fr);gap:.5rem;max-width:28rem}}button{{font-size:1.4rem;padding:1rem .5rem}}.wide{{grid-column:span 4}}</style>\
         <h1>Calculator</h1><h2 class=display id=display>0</h2><div class=keypad>{buttons}</div><p class=status id=status>{status}</p>\
         <p>Scientific: sin cos tan log sqrt power — engine in calculator.tc</p>"
    )
}

/// Breakout page (0.99.0 slice 1): canvas, status/display ids
/// reused so existing scripts still work, left/start/right
/// buttons, and a 50ms frame timer started by Start. No '#'
/// or '%' (page rule). Colours are names, never hex.
pub fn breakout_html_with_status(status: &str) -> String {
    let status = sanitise_breadcrumb(status);
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Breakout</title>\
         <style>body{{font-family:sans-serif;margin:1rem;text-align:center}}canvas{{background:black;width:90vw;max-width:360px}}.status{{color:gray}}button{{font-size:1.4rem;padding:1rem 1.4rem;margin:.3rem}}</style>\
         <h1>Breakout</h1><canvas id=game width=360 height=480></canvas>\
         <h2 class=display id=display>Score 0 Lives 3</h2>\
         <div><button onclick=\"sendTap('left')\">Left</button><button onclick=\"startGame()\">Start</button><button onclick=\"sendTap('right')\">Right</button></div>\
         <p class=status id=status>{status}</p>\
         <script>function sendTap(l){{if(window.Tango){{Tango.tap(l)}}else if(window.ipc){{window.ipc.postMessage('tap:'+l)}}}}\
         var timer=null;function startGame(){{sendTap('start');if(!timer){{timer=setInterval(function(){{sendTap('frame')}},50)}}}}var cv=document.getElementById('game');function drag(e){{var r=cv.getBoundingClientRect();var cx=(e.touches?e.touches[0].clientX:e.clientX);var x=Math.round((cx-r.left)*360/r.width);if(x<0){{x=0}}if(x>360){{x=360}}sendTap('drag:'+x)}}cv.addEventListener('touchmove',function(e){{e.preventDefault();drag(e)}},{{passive:false}});cv.addEventListener('mousemove',function(e){{if(e.buttons){{drag(e)}}}});cv.addEventListener('touchstart',drag);cv.addEventListener('mousedown',drag);</script>"
    )
}
pub fn breakout_html() -> String {
    breakout_html_with_status("shell ready")
}

fn valid_colour(c: &str) -> bool {
    matches!(
        c,
        "black" | "white" | "red" | "orange" | "yellow" | "green" | "blue" | "purple" | "gray"
    )
}
fn int_token(s: &str) -> Option<i64> {
    let n: i64 = s.parse().ok()?;
    (-1000..=2000).contains(&n).then_some(n)
}
/// Validate a draw: line from the program and turn it into a
/// canvas script. Anything malformed is ignored (None), never
/// injected: numbers are range-checked ints, colours are a
/// whitelist, text is escaped.
pub fn draw_script(line: &str) -> Option<String> {
    let body = line.strip_prefix("draw:")?;
    let mut js = String::from("var c=document.getElementById('game');if(c){var x=c.getContext('2d');x.font='18px sans-serif';");
    for command in body.split(';') {
        let parts: Vec<&str> = command.split_whitespace().collect();
        match parts.as_slice() {
            ["clear", colour] if valid_colour(colour) => {
                js.push_str(&format!("x.fillStyle='{colour}';x.fillRect(0,0,360,480);"))
            }
            ["rect", a, b, w, h, colour] if valid_colour(colour) => {
                let (a, b, w, h) = (int_token(a)?, int_token(b)?, int_token(w)?, int_token(h)?);
                js.push_str(&format!(
                    "x.fillStyle='{colour}';x.fillRect({a},{b},{w},{h});"
                ))
            }
            ["circle", a, b, r, colour] if valid_colour(colour) => {
                let (a, b, r) = (int_token(a)?, int_token(b)?, int_token(r)?);
                js.push_str(&format!(
                    "x.fillStyle='{colour}';x.beginPath();x.arc({a},{b},{r},0,6.283);x.fill();"
                ))
            }
            ["text", a, b, colour, words @ ..] if valid_colour(colour) && !words.is_empty() => {
                let (a, b) = (int_token(a)?, int_token(b)?);
                js.push_str(&format!(
                    "x.fillStyle='{colour}';x.fillText(\"{}\",{a},{b});",
                    escape_js(&words.join(" "))
                ));
                // The page heading mirrors the game's score line.
                // It was static HTML ("Score 0 Lives 3") and never
                // updated, so lives looked stuck at 3 on device
                // even though the program decremented them.
                if let ["Score", score, "Lives", lives] = words {
                    let (score, lives) = (int_token(score)?, int_token(lives)?);
                    js.push_str(&format!(
                        "document.getElementById('display').textContent=\"Score {score} Lives {lives}\";"
                    ));
                }
            }
            ["beep", freq] => {
                let freq = int_token(freq)?;
                if !(50..=2000).contains(&freq) {
                    return None;
                }
                js.push_str(&format!("try{{var A=window.AudioContext||window.webkitAudioContext;if(A){{window._ac=window._ac||new A();var o=window._ac.createOscillator();var g=window._ac.createGain();o.frequency.value={freq};g.gain.value=0.05;o.connect(g);g.connect(window._ac.destination);o.start();o.stop(window._ac.currentTime+0.07)}}}}catch(e){{}}"));
            }
            _ => return None,
        }
    }
    js.push_str("}document.getElementById('status').textContent=\"tap received\";");
    Some(js)
}

/// Escape text as a JS double-quoted string body, so program
/// output can never inject script into the page.
fn escape_js(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '<' => escaped.push_str("\\u003c"),
            '>' => escaped.push_str("\\u003e"),
            '&' => escaped.push_str("\\u0026"),
            c if (c as u32) < 0x20 => escaped.push_str(&format!("\\u{:04x}", c as u32)),
            c => escaped.push(c),
        }
    }
    escaped
}

/// Script that puts one captured show line into the display and
/// a plain status into the status line. The status line is the
/// in-app crash/error surface: it starts at "shell ready" in
/// the page, then every tap reports what happened, so a dead
/// bridge, a silent program and an error look different.
pub fn display_and_status_script(text: &str, status: &str) -> String {
    format!(
        "document.getElementById('display').textContent=\"{}\";\
         document.getElementById('status').textContent=\"{}\";",
        escape_js(text),
        escape_js(status)
    )
}

/// Script that updates only the status line (tap arrived but
/// the program showed nothing).
pub fn status_script(status: &str) -> String {
    format!(
        "document.getElementById('status').textContent=\"{}\";",
        escape_js(status)
    )
}

/// Display line plus the usual "tap received" status.
pub fn display_script(text: &str) -> String {
    display_and_status_script(text, "tap received")
}

#[derive(Default)]
struct CaptureHost {
    lines: Vec<String>,
}
impl tango_runtime::Host for CaptureHost {
    fn print_line(&mut self, text: &str) {
        self.lines.push(text.to_string());
    }
}

/// Run work on a 32 MiB stack, like `tango_runtime::run_source`.
/// Session start/tap execute interpreter code whose frames
/// overflowed default stacks on ARM64/Windows in CI #43, and
/// Android's JavaBridge thread (where @JavascriptInterface IPC
/// arrives) has a small stack: a stack overflow there is a
/// native crash catch_unwind cannot catch. Returns None if the
/// thread cannot spawn or panics.
fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, work)
            .ok()?
            .join()
            .ok()
    })
}

/// One tap, start to finish, as a page script. Pure apart from
/// the session: unit-tested without a webview. A panic or a
/// diagnostic becomes the plain error line; the session is kept.
pub fn tap_script(session: &mut Option<tango_runtime::Session>, label: &str) -> String {
    if label.is_empty() || label.chars().count() > 64 {
        return status_script("tap ignored");
    }
    let mut host = CaptureHost::default();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_big_stack(|| match session.as_mut() {
            Some(session) => session.tap(label, &mut host).map_err(|d| format!("{d:?}")),
            None => Err("program did not start".to_string()),
        })
    }));
    match outcome {
        Ok(Some(Ok(()))) => match host.lines.last() {
            Some(line) if line.starts_with("draw:") => {
                draw_script(line).unwrap_or_else(|| status_script("draw ignored"))
            }
            Some(line) => display_script(line),
            None => status_script("tap received, no output"),
        },
        Ok(Some(Err(message))) => {
            eprintln!("{message}");
            display_and_status_script("Something went wrong — press C", "error — press C")
        }
        _ => {
            eprintln!("tap panicked; session kept");
            display_and_status_script("Something went wrong — press C", "error — press C")
        }
    }
}

// ---- Breadcrumb diagnostic (0.96.0) ----
// 0.95 still crashes on tap and Termux logcat can only read its
// own logs (READ_LOGS is privileged), so the app records its
// own furthest stage in private storage, flushed at each stage.
// On the next launch the status line shows the previous run's
// last stage, naming the crashing step in one install + one tap.
//
// Path: tao/wry expose no Android filesDir, and there is no JNI
// dependency to ask Context.getFilesDir(), so on Android use
// the app-private path for our fixed package id
// (/data/data/uk.tangocode.shell/files, primary user). The
// TANGO_BREADCRUMB_FILE env var overrides (desktop/tests);
// otherwise fall back to $HOME. Writes never fail the app:
// every error is ignored, the diagnostic must not be the crash.

/// Where the breadcrumb file lives, if anywhere writable is
/// known. Pure given the env values, so it is unit-testable.
pub fn breadcrumb_path_from(
    override_file: Option<&str>,
    home: Option<&str>,
    android: bool,
) -> Option<std::path::PathBuf> {
    if let Some(path) = override_file.filter(|p| !p.is_empty()) {
        return Some(std::path::PathBuf::from(path));
    }
    if android {
        return Some(std::path::PathBuf::from(
            "/data/data/uk.tangocode.shell/files/breadcrumb.txt",
        ));
    }
    home.filter(|h| !h.is_empty())
        .map(|h| std::path::PathBuf::from(h).join(".tangocode-breadcrumb.txt"))
}

fn breadcrumb_path() -> Option<std::path::PathBuf> {
    breadcrumb_path_from(
        std::env::var("TANGO_BREADCRUMB_FILE").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        cfg!(target_os = "android"),
    )
}

/// One safe line: no '#', '%', markup or newlines, capped, so a
/// breadcrumb can go into the loadData page status verbatim.
pub fn sanitise_breadcrumb(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " .,:;()/_-+=*".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    cleaned.trim().chars().take(120).collect()
}

/// Append one flushed stage line. Creates parent dirs.
pub fn write_breadcrumb_to(path: &std::path::Path, stage: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{}", sanitise_breadcrumb(stage));
        let _ = file.flush();
        let _ = file.sync_all();
    }
}

fn breadcrumb(stage: &str) {
    if let Some(path) = breadcrumb_path() {
        write_breadcrumb_to(&path, stage);
    }
}

/// Previous run's furthest stage: last non-empty line.
pub fn read_previous_breadcrumb_from(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| sanitise_breadcrumb(line))
}

/// Status line for this launch naming the previous run.
pub fn launch_status(previous: Option<&str>) -> String {
    match previous {
        Some(stage) if !stage.is_empty() => {
            format!("last run reached: {}", sanitise_breadcrumb(stage))
        }
        _ => "shell ready".to_string(),
    }
}

/// Read previous stage, start a fresh file with stage 0, and
/// install a panic hook that appends the panic message (a Rust
/// panic then leaves evidence even if it unwinds across JNI).
/// Returns the launch status line.
fn begin_breadcrumbs() -> String {
    let path = breadcrumb_path();
    let previous = path.as_deref().and_then(read_previous_breadcrumb_from);
    if let Some(path) = &path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, "");
    }
    breadcrumb("stage 0 started");
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            let location = info
                .location()
                .map(|l| format!(" at {}:{}", l.file(), l.line()))
                .unwrap_or_default();
            breadcrumb(&format!("panic: {message}{location}"));
            previous_hook(info);
        }));
    });
    launch_status(previous.as_deref())
}

#[cfg(not(target_os = "android"))]
pub fn run(html: String, program_source: String) {
    // Architecture (0.95.0 tap-crash fix): the IPC handler runs
    // synchronously on Android's JavaBridge thread via JNI
    // (wry Ipc.kt @JavascriptInterface -> binding.rs ipc(), no
    // panic guard in wry), so it must do almost nothing: parse
    // the label and enqueue a user event. The event-loop thread
    // owns the Session and the WebView and is the only place
    // taps execute or scripts evaluate. The 0.91 blank screen
    // was the '#' loadData truncation, not the user-event loop,
    // so EventLoopBuilder::with_user_event is safe to use now.
    let status = begin_breadcrumbs();
    let html = html.replacen(">shell ready<", &format!(">{status}<"), 1);
    let mut session = on_big_stack(|| {
        let mut host = CaptureHost::default();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tango_runtime::Session::start(&program_source, &mut host).ok()
        }))
        .unwrap_or(None)
    })
    .flatten();
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("TangoCode")
        .build(&event_loop)
        .expect("window");
    let webview = WebViewBuilder::new(&window)
        .with_html(html)
        .with_ipc_handler(move |request| {
            // Enqueue only. No session, no webview, no locks,
            // no evaluate_script on the bridge thread.
            if let Some(label) = request.body().strip_prefix("tap:") {
                breadcrumb(&format!("stage 1 ipc received {label}"));
                let _ = proxy.send_event(label.to_string());
            }
        })
        .build()
        .expect("webview");
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(label) => {
                breadcrumb(&format!("stage 2 event loop received {label}"));
                let script = tap_script(&mut session, &label);
                breadcrumb("stage 3 tap done");
                let _ = webview.evaluate_script(&script);
                breadcrumb("stage 4 evaluate_script returned");
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

// ---- Own minimal Android host (0.97.0, ADR 0020) ----
// Breadcrumb evidence: panic in a function that cannot unwind
// at wry/tao JNI IPC. Android no longer uses wry/tao at all:
// Kotlin MainActivity owns a WebView, @JavascriptInterface
// tap(label) hops to UI thread, calls nativeTap, and
// evaluateJavascript runs the returned script. These externs
// catch_unwind and never panic across JNI.
#[cfg(target_os = "android")]
static ANDROID_SESSION: std::sync::Mutex<Option<tango_runtime::Session>> =
    std::sync::Mutex::new(None);

#[cfg(target_os = "android")]
fn android_start() -> String {
    let status = begin_breadcrumbs();
    let session = on_big_stack(|| {
        let mut host = CaptureHost::default();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tango_runtime::Session::start(BREAKOUT_SOURCE, &mut host).ok()
        }))
        .unwrap_or(None)
    })
    .flatten();
    if let Ok(mut guard) = ANDROID_SESSION.lock() {
        *guard = session;
    }
    breadcrumb("stage 0 native start done");
    breakout_html_with_status(&status)
}

#[cfg(target_os = "android")]
fn android_tap(label: &str) -> String {
    breadcrumb(&format!("stage 1 native tap {label}"));
    let script = match ANDROID_SESSION.lock() {
        Ok(mut guard) => tap_script(&mut guard, label),
        Err(poisoned) => tap_script(&mut poisoned.into_inner(), label),
    };
    breadcrumb("stage 2 native tap done");
    script
}

#[cfg(target_os = "android")]
fn jni_string(env: &mut jni::JNIEnv, text: &str) -> jni::sys::jstring {
    match env.new_string(text) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_uk_tangocode_shell_MainActivity_nativeStart(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
) -> jni::sys::jstring {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let html = android_start();
        jni_string(&mut env, &html)
    }))
    .unwrap_or_else(|_| {
        // Still inside the extern: never unwind into the JVM.
        // A null string is the plain failure the host can show.
        std::ptr::null_mut()
    })
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_uk_tangocode_shell_MainActivity_nativeTap(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    label: jni::objects::JString,
) -> jni::sys::jstring {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let label: String = env.get_string(&label).map(|s| s.into()).unwrap_or_default();
        let script = android_tap(&label);
        jni_string(&mut env, &script)
    }))
    .unwrap_or_else(|_| std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingHost {
        lines: Vec<String>,
    }
    impl tango_runtime::Host for RecordingHost {
        fn print_line(&mut self, text: &str) {
            self.lines.push(text.to_string());
        }
    }

    #[test]
    fn calculator_page_has_every_keypad_button() {
        let html = calculator_html();
        assert!(html.contains("<title>Calculator</title>"));
        assert!(html.contains("<h2 class=display id=display>0</h2>"));
        assert!(html.contains("id=status"));
        assert!(!html.contains('#'), "loadData truncates at #");
        assert!(!html.contains('%'), "loadData URL-decodes %");
        assert!(html.contains("grid-template-columns:repeat(4,1fr)"));
        assert!(html.contains("class=wide"));
        assert_eq!(CALCULATOR_BUTTONS.len(), 17);
        for label in CALCULATOR_BUTTONS {
            assert!(
                html.contains(&format!("postMessage('tap:{label}')")),
                "missing tap:{label}"
            );
            assert!(
                html.contains(&format!(">{label}</button>")),
                "missing {label}"
            );
        }
        assert!(!html.contains("<h1>TangoCode</h1>"), "placeholder is gone");
    }

    #[test]
    fn display_script_escapes_program_output() {
        let script = display_script("</script><b>\"x\"\\n");
        assert!(!script.contains("</script>"));
        assert!(script.contains("\\u003c/script\\u003e"));
        assert!(script.contains("getElementById('display')"));
    }

    #[test]
    fn status_scripts_escape_and_report() {
        let script = status_script("</script>\"boom\"");
        assert!(!script.contains("</script>"));
        assert!(script.contains("\\u003c/script\\u003e"));
        assert!(script.contains("getElementById('status')"));
        let both = display_and_status_script("15", "error — press C");
        assert!(both.contains("getElementById('display')"));
        assert!(both.contains("error — press C"));
        assert!(display_script("7").contains("tap received"));
        // Scripts go through evaluate_script, not loadData, but
        // keep them free of '#'/'%' anyway so the page rule is
        // impossible to break by copying a script into the HTML.
        assert!(!both.contains('#') && !both.contains('%'));
        assert!(!script.contains('#') && !script.contains('%'));
    }

    #[test]
    fn tap_script_runs_on_big_stack_and_reports() {
        let mut session = {
            let mut host = RecordingHost::default();
            tango_runtime::Session::start(CALCULATOR_SOURCE, &mut host).ok()
        };
        assert!(session.is_some());
        for tap in ["7", "+", "8"] {
            let script = tap_script(&mut session, tap);
            assert!(script.contains("tap received"), "{script}");
            assert!(!script.contains('#') && !script.contains('%'));
        }
        let script = tap_script(&mut session, "=");
        assert!(script.contains("\"15\""), "{script}");
        // Malformed labels are ignored, never crash.
        assert!(tap_script(&mut session, "").contains("tap ignored"));
        assert!(tap_script(&mut session, &"x".repeat(65)).contains("tap ignored"));
        // No session: plain error line, still a script.
        let mut none: Option<tango_runtime::Session> = None;
        assert!(tap_script(&mut none, "7").contains("error"));
    }

    #[test]
    fn bundled_calculator_taps_through_a_session() {
        assert!(CALCULATOR_SOURCE.contains("function on_tap"));
        let mut host = RecordingHost::default();
        let mut session =
            tango_runtime::Session::start(CALCULATOR_SOURCE, &mut host).expect("start");
        for tap in ["7", "+", "8", "="] {
            session.tap(tap, &mut host).expect("tap");
        }
        assert_eq!(host.lines.last().map(String::as_str), Some("15"));
        session.tap("C", &mut host).expect("clear");
        assert_eq!(host.lines.last().map(String::as_str), Some("0"));
    }

    #[test]
    fn breakout_page_and_draw_script_are_safe() {
        let html = breakout_html();
        assert!(html.contains("<canvas id=game width=360 height=480>"));
        assert!(html.contains("sendTap('left')") && html.contains("startGame()"));
        assert!(html.contains("setInterval") && html.contains(",50)"));
        assert!(!html.contains('#') && !html.contains('%'));
        assert!(BREAKOUT_SOURCE.contains("function on_tap"));
        let script = draw_script(
            "draw:clear black;rect 1 2 3 4 red;circle 5 6 7 yellow;text 1 2 white Score 0",
        )
        .unwrap();
        assert!(script.contains("fillRect(1,2,3,4)") && script.contains("arc(5,6,7"));
        assert!(draw_script("draw:rect 1 2 3 4 evil;alert(1)").is_none());
        assert!(draw_script("draw:text 1 2 white </script>")
            .unwrap()
            .contains("\\u003c"));
        let mut session = {
            let mut host = RecordingHost::default();
            tango_runtime::Session::start(BREAKOUT_SOURCE, &mut host).ok()
        };
        assert!(tap_script(&mut session, "start").contains("fillRect"));
        assert!(tap_script(&mut session, "frame").contains("arc(183,296,8"));
        assert!(html.contains("touchmove") && html.contains("drag:"));
        assert!(draw_script("draw:beep 880")
            .unwrap()
            .contains("frequency.value=880"));
        assert!(draw_script("draw:beep 99999").is_none());
        assert!(draw_script("draw:beep evil").is_none());
        assert!(draw_script("draw:rect 99999 0 1 1 red").is_none());
        assert!(draw_script("draw:clear pink").is_none());
        // Score line updates the page heading, not only canvas:
        // static heading made lives look stuck at 3 on device.
        let score_script =
            draw_script("draw:clear black;text 10 25 white Score 20 Lives 2").unwrap();
        assert!(
            score_script.contains("getElementById('display').textContent=\"Score 20 Lives 2\""),
            "{score_script}"
        );
        assert!(draw_script("draw:text 10 25 white Score evil Lives 2").is_none());
        assert!(tap_script(&mut session, "drag:180").contains("fillRect(145,450,70,10)"));
        assert!(tap_script(&mut session, "drag:9999").contains("fillRect(290,450,70,10)"));
        assert!(tap_script(&mut session, "drag:-50").contains("fillRect(0,450,70,10)"));
        assert!(tap_script(&mut session, "drag:evil").contains("fillRect"));
    }
    #[test]
    fn breadcrumb_path_prefers_override_then_android_then_home() {
        assert_eq!(
            breadcrumb_path_from(Some("/tmp/x.txt"), Some("/home/j"), true),
            Some(std::path::PathBuf::from("/tmp/x.txt"))
        );
        assert_eq!(
            breadcrumb_path_from(None, Some("/home/j"), true),
            Some(std::path::PathBuf::from(
                "/data/data/uk.tangocode.shell/files/breadcrumb.txt"
            ))
        );
        assert_eq!(
            breadcrumb_path_from(None, Some("/home/j"), false),
            Some(std::path::PathBuf::from(
                "/home/j/.tangocode-breadcrumb.txt"
            ))
        );
        assert_eq!(breadcrumb_path_from(Some(""), None, false), None);
    }

    #[test]
    fn breadcrumb_roundtrip_keeps_furthest_stage() {
        let dir =
            std::env::temp_dir().join(format!("tango-breadcrumb-test-{}", std::process::id()));
        let path = dir.join("files/breadcrumb.txt");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read_previous_breadcrumb_from(&path), None);
        write_breadcrumb_to(&path, "stage 0 started");
        write_breadcrumb_to(&path, "stage 1 ipc received 7");
        write_breadcrumb_to(&path, "stage 2 event loop received 7");
        assert_eq!(
            read_previous_breadcrumb_from(&path).as_deref(),
            Some("stage 2 event loop received 7")
        );
        assert_eq!(
            launch_status(read_previous_breadcrumb_from(&path).as_deref()),
            "last run reached: stage 2 event loop received 7"
        );
        assert_eq!(launch_status(None), "shell ready");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn breadcrumb_status_cannot_break_the_page() {
        let dirty = "stage 9 <script>#100%\nboom";
        let clean = sanitise_breadcrumb(dirty);
        assert!(!clean.contains('#') && !clean.contains('%'));
        assert!(!clean.contains('<') && !clean.contains('\n'));
        let html = calculator_html_with_status(&launch_status(Some(dirty)));
        assert!(!html.contains('#') && !html.contains('%'));
        assert!(html.contains("last run reached:"));
        assert!(calculator_html().contains(">shell ready<"));
    }
}
