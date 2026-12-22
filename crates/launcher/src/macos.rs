//! macOS glue that needs the Objective-C runtime: `warpzone://` links reach
//! an app as an Apple Event (`GURL`), not as a command-line argument.
//! [`install`] registers a handler for it; the links go to the same channel
//! as the arguments of a second start ([`set_sink`]), and links that arrive
//! before the window exists wait until then.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability, sel};
use std::sync::Mutex;
use std::sync::mpsc::Sender;

/// `kInternetEventClass` and `kAEGetURL`, both 'GURL'.
const GURL: u32 = u32::from_be_bytes(*b"GURL");
/// `keyDirectObject`, '----'.
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

type Sink = (Sender<Vec<String>>, Box<dyn Fn() + Send>);
static SINK: Mutex<Option<Sink>> = Mutex::new(None);
static EARLY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn deliver(url: String) {
    log::info!("link from macOS: {}", url.split('#').next().unwrap_or_default());
    let sink = SINK.lock().unwrap_or_else(|e| e.into_inner());
    match &*sink {
        Some((tx, wake)) => {
            let _ = tx.send(vec![url]);
            wake();
        }
        None => EARLY.lock().unwrap_or_else(|e| e.into_inner()).push(url),
    }
}

declare_class!(
    struct UrlHandler;

    unsafe impl ClassType for UrlHandler {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "WarpzoneUrlHandler";
    }

    impl DeclaredClass for UrlHandler {}

    unsafe impl UrlHandler {
        #[method(handleGetURL:withReplyEvent:)]
        fn handle_get_url(&self, event: *mut AnyObject, _reply: *mut AnyObject) {
            if event.is_null() {
                return;
            }
            // [[event paramDescriptorForKeyword:keyDirectObject] stringValue]
            let s = unsafe {
                let param: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                if param.is_null() {
                    return;
                }
                let ns: *mut AnyObject = msg_send![param, stringValue];
                if ns.is_null() {
                    return;
                }
                let p: *const std::ffi::c_char = msg_send![ns, UTF8String];
                if p.is_null() {
                    return;
                }
                std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
            };
            deliver(s);
        }
    }
);

impl UrlHandler {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        unsafe { msg_send_id![super(this), init] }
    }
}

/// Register for `warpzone://` links. Call it before the window opens (a
/// link that started the app arrives while it finishes launching) and again
/// once it is open, in case AppKit put its own handler in place meanwhile.
pub fn install() {
    // The handler lives as long as the app: the event manager does not retain it.
    let handler = Retained::into_raw(UrlHandler::new());
    unsafe {
        let mgr: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![mgr, setEventHandler: handler.cast::<AnyObject>(), andSelector: sel!(handleGetURL:withReplyEvent:), forEventClass: GURL, andEventID: GURL];
    }
}

/// Where links go from now on; the ones that came early are handed over.
pub fn set_sink(tx: Sender<Vec<String>>, wake: impl Fn() + Send + 'static) {
    let early = std::mem::take(&mut *EARLY.lock().unwrap_or_else(|e| e.into_inner()));
    for url in early {
        let _ = tx.send(vec![url]);
    }
    wake();
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some((tx, Box::new(wake)));
}
