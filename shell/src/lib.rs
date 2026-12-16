//! Shared shell run logic for desktop and Android hosts.
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoop}, window::WindowBuilder};
use wry::WebViewBuilder;
pub fn run(html: String, program_source: String) {
    let session = std::sync::Mutex::new({
        let mut host = tango_runtime::StdoutHost::default();
        tango_runtime::Session::start(&program_source, &mut host).ok()
    });
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new().with_title("TangoCode").build(&event_loop).expect("window");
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
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}
#[cfg(target_os = "android")]
fn start_app() {
    run("<h1>TangoCode</h1>".into(), String::new());
}
#[cfg(target_os = "android")]
mod android {
    use super::start_app;
    const _: () = {
        wry::android_binding!(uk_tangocode, shell);
        tao::android_binding!(uk_tangocode, shell, WryActivity, wry::android_setup, start_app);
    };
}
