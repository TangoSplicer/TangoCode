//! TangoCode shell: window (tao) + web-view (wry) showing a screen page.
//! Usage: tango-shell <page.html>
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoop}, window::WindowBuilder};
use wry::WebViewBuilder;
fn main() {
    let page = std::env::args().nth(1).unwrap_or_else(|| "screen.html".into());
    let html = std::fs::read_to_string(&page).unwrap_or_else(|_| "<h1>TangoCode</h1>".into());
    let program_source = std::env::args().nth(2)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    // One persistent session per app: state survives taps.
    let session = std::sync::Mutex::new({
        let mut host = tango_runtime::StdoutHost::default();
        tango_runtime::Session::start(&program_source, &mut host).ok()
    });
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new().with_title("TangoCode").build(&event_loop).unwrap();
    let _webview = WebViewBuilder::new(&window)
        .with_html(html)
        .with_ipc_handler(move |request| {
            // Bridge: page taps arrive as "tap:<label>" and route
            // to the program's on_tap function, in TangoCode.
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
        .unwrap();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}
