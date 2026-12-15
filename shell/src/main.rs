//! TangoCode shell: window (tao) + web-view (wry) showing a screen page.
//! Usage: tango-shell <page.html>
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoop}, window::WindowBuilder};
use wry::WebViewBuilder;
fn main() {
    let page = std::env::args().nth(1).unwrap_or_else(|| "screen.html".into());
    let html = std::fs::read_to_string(&page).unwrap_or_else(|_| "<h1>TangoCode</h1>".into());
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new().with_title("TangoCode").build(&event_loop).unwrap();
    let _webview = WebViewBuilder::new(&window)
        .with_html(html)
        .with_ipc_handler(|request| {
            // Bridge: page taps arrive here as plain text, e.g. "tap:7".
            // Next slice routes these to TangoCode closures.
            println!("bridge: {}", request.body());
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
