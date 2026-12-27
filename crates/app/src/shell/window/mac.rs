//! What a Mac tells the app through its delegate and winit does not pass on: files to open, the dock icon
//! pressed, and being asked to quit by the system.
//!
//! winit installs a delegate of its own, so the methods are added to its class.

use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::{mem, ptr};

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
    // SAFETY: every NSApplication has `delegate`, which gives an object or nil.
    let delegate: *mut AnyObject = unsafe { msg_send![&app, delegate] };
    // SAFETY: the delegate is winit's, which the event loop keeps for as long as it lives.
    let Some(delegate) = (unsafe { delegate.as_ref() }) else {
        return;
    };
    let class = ptr::from_ref::<AnyClass>(delegate.class()).cast_mut();
    // SAFETY: a method is called by the signature it was added with, which each call of `add_method` below states.
    // The pointer itself is only kept.
    let open_urls = unsafe {
        mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, &NSArray<NSURL>), Imp>(
            open_urls,
        )
    };
    // SAFETY: as above.
    let reopen = unsafe {
        mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, Bool) -> Bool, Imp>(
            reopen,
        )
    };
    // SAFETY: as above.
    let should_terminate = unsafe {
        mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize, Imp>(
            should_terminate,
        )
    };
    // How the runtime writes a BOOL differs between the processors.
    let reopen_types = if cfg!(target_arch = "aarch64") {
        c"B@:@B"
    } else {
        c"c@:@c"
    };
    // SAFETY: the class is that of a live object, and `open_urls` takes what `application:openURLs:` is sent.
    unsafe { add_method(class, sel!(application:openURLs:), open_urls, c"v@:@@") };
    // SAFETY: the class is that of a live object, and `reopen` takes and gives what this method does.
    unsafe {
        add_method(
            class,
            sel!(applicationShouldHandleReopen:hasVisibleWindows:),
            reopen,
            reopen_types,
        );
    }
    // SAFETY: the class is that of a live object, and `should_terminate` takes and gives what this method does.
    unsafe {
        add_method(
            class,
            sel!(applicationShouldTerminate:),
            should_terminate,
            c"Q@:@",
        );
    }
    // The delegate is set again because which methods it has is noted when it is set.
    // SAFETY: an application may be without a delegate for a moment.
    let () = unsafe { msg_send![&app, setDelegate: ptr::null::<AnyObject>()] };
    // SAFETY: it is the delegate it had.
    let () = unsafe { msg_send![&app, setDelegate: delegate] };
}

/// Adds a method to a class, unless it has one of that name.
///
/// # Safety
///
/// `class` must be a registered class, and `function` must have the signature that `types` describes, which must be
/// the one the method `name` is called with.
unsafe fn add_method(class: *mut AnyClass, name: Sel, function: Imp, types: &CStr) {
    // SAFETY: the caller answers for the class and the signature, and `types` ends in a nul.
    unsafe { objc2::ffi::class_addMethod(class, name, function, types.as_ptr()) };
}
