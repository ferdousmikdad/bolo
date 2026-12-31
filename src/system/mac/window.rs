//! Bolo's window and the page in it. It is made when it is first opened;
//! closing it leaves Bolo running.

use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSWindow,
    NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{
    NSNotification, NSNumber, NSObjectNSKeyValueCoding, NSPoint, NSRect, NSSize, NSString,
    ns_string,
};
use objc2_web_kit::{
    WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKWebView,
    WKWebViewConfiguration,
};
use serde_json::Value;

use crate::page;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BoloPage"]
    struct Hears;

    // SAFETY: nothing to keep to.
    unsafe impl NSObjectProtocol for Hears {}

    // SAFETY: the method has the arguments the protocol gives.
    unsafe impl NSWindowDelegate for Hears {
        #[unsafe(method(windowWillClose:))]
        fn closes(&self, _: &NSNotification) {
            super::closed();
        }
    }

    // SAFETY: the method has the arguments the protocol gives.
    unsafe impl WKScriptMessageHandler for Hears {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn hears(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: a plain question.
            let body = unsafe { message.body() };
            if let Ok(text) = body.downcast::<NSString>() {
                super::asked(&text.to_string());
            }
        }
    }
);

pub struct Window {
    window: Retained<NSWindow>,
    page: Retained<WKWebView>,
    /// The window tells it, and does not keep it.
    _hears: Retained<Hears>,
    /// What the page was told last.
    live: Value,
    /// The page is there and listens.
    ready: bool,
}

impl Window {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let area = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1020.0, 700.0));
        // SAFETY: the usual way to make a window. It is kept, so closing it
        // must not free it.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                area,
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable
                    | NSWindowStyleMask::Resizable
                    | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(ns_string!("Bolo"));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        window.setContentMinSize(NSSize::new(760.0, 480.0));
        window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        // SAFETY: the usual way to make a page; the names are macOS's own.
        let (page, hears) = unsafe {
            let hears: Retained<Hears> = msg_send![super(Hears::alloc(mtm).set_ivars(())), init];
            let choices = WKWebViewConfiguration::new(mtm);
            choices
                .userContentController()
                .addScriptMessageHandler_name(
                    ProtocolObject::from_ref(&*hears),
                    ns_string!("bolo"),
                );
            let page =
                WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), area, &choices);
            // No white flash before it is drawn.
            page.setValue_forKey(
                Some(&NSNumber::new_bool(false)),
                ns_string!("drawsBackground"),
            );
            page.loadHTMLString_baseURL(&NSString::from_str(page::HTML), None);
            (page, hears)
        };
        window.setContentView(Some(&page));
        window.setDelegate(Some(ProtocolObject::from_ref(&*hears)));
        window.center();
        // Where the user left it.
        window.setFrameAutosaveName(ns_string!("Bolo"));
        Self {
            window,
            page,
            _hears: hears,
            live: Value::Null,
            ready: false,
        }
    }

    pub fn open(&self) {
        let application = NSApplication::sharedApplication(self.window.mtm());
        // From now on it is in the Dock like any other.
        application.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        #[allow(deprecated)]
        application.activateIgnoringOtherApps(true);
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&self.page));
    }

    pub fn visible(&self) -> bool {
        self.window.isVisible()
    }

    /// `light`, `dark`, or anything else for the computer's own.
    pub fn look(&self, look: &str) {
        // SAFETY: names macOS gives.
        let name = unsafe {
            match look {
                "light" => Some(NSAppearanceNameAqua),
                "dark" => Some(NSAppearanceNameDarkAqua),
                _ => None,
            }
        };
        let look = name.and_then(NSAppearance::appearanceNamed);
        self.window.setAppearance(look.as_deref());
    }

    fn run(&self, news: &Value) {
        let script = NSString::from_str(&format!("bolo({news})"));
        // SAFETY: what the script gives back is not asked for.
        unsafe {
            self.page
                .evaluateJavaScript_completionHandler(&script, None)
        };
    }

    /// Everything, once the page asks for it.
    pub fn begin(&mut self, all: Value) {
        self.ready = true;
        self.live = Value::Null;
        self.run(&serde_json::json!({ "all": all }));
        // To try the page: what a user would do, as a script.
        #[cfg(debug_assertions)]
        if let Some(script) = std::env::var_os("BOLO_SCRIPT")
            && let Ok(script) = std::fs::read_to_string(script)
        {
            // SAFETY: what the script gives back is not asked for.
            unsafe {
                let script = NSString::from_str(&script);
                self.page
                    .evaluateJavaScript_completionHandler(&script, None);
            }
        }
    }

    pub fn tell(&self, news: &Value) {
        if self.ready {
            self.run(news);
        }
    }

    /// Only when something is different.
    pub fn live(&mut self, live: Value) {
        if self.ready && self.live != live {
            self.run(&serde_json::json!({ "live": live }));
            self.live = live;
        }
    }

    #[cfg(debug_assertions)]
    pub fn page(&self) -> Retained<WKWebView> {
        self.page.clone()
    }

    /// The window itself, for what must not happen while Bolo is held.
    pub fn itself(&self) -> Retained<NSWindow> {
        self.window.clone()
    }
}

/// Follow the mouse until its button is let go.
pub fn drag(window: &NSWindow) {
    let event = NSApplication::sharedApplication(window.mtm()).currentEvent();
    if NSEvent::pressedMouseButtons() & 1 == 1
        && let Some(event) = event
    {
        window.performWindowDragWithEvent(&event);
    }
}
