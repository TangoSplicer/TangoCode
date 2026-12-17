//! Shared shell run logic for desktop and Android hosts.
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

/// The bundled calculator program, embedded at compile time so a
/// fresh Android install has a real TangoCode program to run —
/// no files need to exist on the phone first. This is the same
/// source the runtime tests tap through a Session.
pub const CALCULATOR_SOURCE: &str = include_str!("../../apps/calculator/screen.tc");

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
    let mut buttons = String::new();
    for label in CALCULATOR_BUTTONS {
        let class = if label == "0" { " class=wide" } else { "" };
        buttons.push_str(&format!(
            "<button{class} onclick=\"window.ipc && window.ipc.postMessage('tap:{label}')\">{label}</button>"
        ));
    }
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Calculator</title>\
         <style>body{{font-family:sans-serif;margin:1rem}}.display{{font-size:2.5rem;min-height:3rem;word-break:break-all}}.status{{color:gray}}.keypad{{display:grid;grid-template-columns:repeat(4,1fr);gap:.5rem;max-width:28rem}}button{{font-size:1.4rem;padding:1rem .5rem}}.wide{{grid-column:span 4}}</style>\
         <h1>Calculator</h1><h2 class=display id=display>0</h2><div class=keypad>{buttons}</div><p class=status id=status>shell ready</p>\
         <p>Scientific: sin cos tan log sqrt power — engine in calculator.tc</p>"
    )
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
                let _ = proxy.send_event(label.to_string());
            }
        })
        .build()
        .expect("webview");
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(label) => {
                let script = tap_script(&mut session, &label);
                let _ = webview.evaluate_script(&script);
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

#[cfg(target_os = "android")]
fn start_app() {
    // Fresh install shows the calculator, not a placeholder:
    // bundled page + bundled program, taps routed to on_tap
    // through the persistent Session in run().
    run(calculator_html(), CALCULATOR_SOURCE.to_string());
}

#[cfg(target_os = "android")]
mod android {
    use super::start_app;
    const _: () = {
        wry::android_binding!(uk_tangocode, shell);
        tao::android_binding!(
            uk_tangocode,
            shell,
            WryActivity,
            wry::android_setup,
            start_app
        );
    };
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
}
