//! What a Mac tells the app through its delegate and winit does not pass on: files to open, the dock icon
//! pressed, and being asked to quit by the system.
//!
//! winit installs a delegate of its own, so the methods are added to its class.

use std::path::PathBuf;
use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSURL};

use crate::shell::app::Post;
use crate::shell::event::Event;

/// The delegate's methods are plain functions with nowhere else to keep this. Set once.
static POST: OnceLock<Post> = OnceLock::new();

fn post(event: Event) {
    if let Some(post) = POST.get() {
        post(event);
    }
}

extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: *mut AnyObject, urls: &NSArray<NSURL>) {
    let files: Vec<PathBuf> = urls
        .iter()
        .filter_map(|url| url.path())
        .map(|path| PathBuf::from(path.to_string()))
        .collect();
    post(Event::Second(files));
}

extern "C-unwind" fn reopen(_: &AnyObject, _: Sel, _: *mut AnyObject, visible: Bool) -> Bool {
    if !visible.as_bool() {
        post(Event::Reopen);
    }
    Bool::YES
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    // Not yet: there may be unsaved work to ask about. Quitting then goes through the event loop.
    post(Event::QuitRequested);
    0
}

/// Adds the methods. Call it once the event loop exists and before it runs, so that a file that started the app
/// is heard of.
pub(super) fn install(to: Post) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if POST.set(to).is_err() {
        return;
    }
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: each function's signature is that of the method it is added as, and the types say so. The delegate
    // is set again because which methods it has is noted when it is set.
    unsafe {
        let delegate: *mut AnyObject = msg_send![&app, delegate];
        let Some(delegate) = delegate.as_ref() else {
            return;
        };
        let class = std::ptr::from_ref::<AnyClass>(delegate.class()).cast_mut();
        let add = |name: Sel, function: Imp, types: &std::ffi::CStr| {
            objc2::ffi::class_addMethod(class, name, function, types.as_ptr());
        };
        add(
            sel!(application:openURLs:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, &NSArray<NSURL>),
                Imp,
            >(open_urls),
            c"v@:@@",
        );
        add(
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, Bool) -> Bool,
                Imp,
            >(reopen),
            if cfg!(target_arch = "aarch64") {
                c"B@:@B"
            } else {
                c"c@:@c"
            },
        );
        add(
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                Imp,
            >(should_terminate),
            c"Q@:@",
        );
        let () = msg_send![&app, setDelegate: std::ptr::null::<AnyObject>()];
        let () = msg_send![&app, setDelegate: delegate];
    }
}
