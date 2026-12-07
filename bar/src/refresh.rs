use std::sync::Mutex;

use blit_desktop::EventLoopProxy;

static PROXIES: Mutex<Vec<EventLoopProxy<()>>> = Mutex::new(Vec::new());

/// keeps a window's proxy so background workers can wake every window.
pub fn register(proxy: EventLoopProxy<()>) {
    PROXIES.lock().unwrap().push(proxy);
}

/// requests a rebuild on every registered window.
pub fn broadcast() {
    for proxy in PROXIES.lock().unwrap().iter() {
        _ = proxy.send_event(());
    }
}
