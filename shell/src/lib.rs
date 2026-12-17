//! Shared shell run logic for desktop and Android hosts.
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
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
    "C", "7", "8", "9", "/", "4", "5", "6", "*", "1", "2", "3", "-", "0", ".", "=", "+",
];

/// The calculator page, matching what `screen.tc` generates with
/// the screen stdlib (`screen.page` + `screen.heading("0")` +
/// one `screen.button` per label + the scientific paragraph).
/// It is built here because the program's own page generation
/// writes `calculator.html` to a file, and a fresh install has
/// no file to read back. Labels are fixed constants, so no
/// escaping is needed; user text never reaches this page.
pub fn calculator_html() -> String {
    let mut buttons = String::new();
    for label in CALCULATOR_BUTTONS {
        buttons.push_str(&format!(
            "<button onclick=\"window.ipc && window.ipc.postMessage('tap:{label}')\">{label}</button>"
        ));
    }
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'>\
         <title>Calculator</title>\
         <style>body{{font-family:sans-serif;margin:2rem}}button{{font-size:1.2rem;padding:.6rem 1rem;margin:.2rem}}</style>\
         <h1>Calculator</h1><h2>0</h2>{buttons}\
         <p>Scientific: sin cos tan log sqrt power — engine in calculator.tc</p>"
    )
}

pub fn run(html: String, program_source: String) {
    let session = std::sync::Mutex::new({
        let mut host = tango_runtime::StdoutHost::default();
        tango_runtime::Session::start(&program_source, &mut host).ok()
    });
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("TangoCode")
        .build(&event_loop)
        .expect("window");
    let _webview = WebViewBuilder::new(&window)
        .with_html(html)
        .with_ipc_handler(move |request| {
            let body = request.body().to_string();
            if let Some(label) = body.strip_prefix("tap:") {
                let mut host = tango_runtime::StdoutHost::default();
                if let Ok(mut guard) = session.lock() {
                    if let Some(session) = guard.as_mut() {
                        if let Err(diagnostic) = session.tap(label, &mut host) {
                            eprintln!("{diagnostic:?}");
                        }
                    }
                }
            }
        })
        .build()
        .expect("webview");
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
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
        assert!(html.contains("<h2>0</h2>"));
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
