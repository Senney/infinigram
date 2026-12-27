//! The functions JavaScript calls, and the ones it provides. Plain numbers only, with strings as an address and a
//! length, so that a few lines of loader are enough. Built only for WebAssembly.
//!
//! This is the only unsafe code of the crate: there is no safe way to take an address from JavaScript. What makes it
//! sound is what `web/main.js` does. It runs on one thread, it calls one export at a time, and no import calls back into
//! the module before it returns (a picture that loads is told of later). It passes a string as what [`alloc`] gave,
//! after filling it, and passes it once. The handle it passes is what [`open`] gave, and there is no call that frees it.
//!
//! The exports are not mangled, as JavaScript finds them by name. That is sound because the module is linked from these
//! crates alone, and nothing else in them has any of these names.

use std::collections::HashSet;
use std::ptr;

use infinigram_core::icons::{self, Icon};
use infinigram_core::model::Diagram;
use infinigram_draw::{Face, Size};
use infinigram_scene::{Motion, Wheel};

use crate::canvas_surface::{self, Host};
use crate::page::{Click, Page};

/// What JavaScript provides.
mod imports {
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        pub(super) fn measure(at: *const u8, len: usize, face: u32) -> f64;
        pub(super) fn picture(id: *const u8, id_len: usize, src: *const u8, src_len: usize);
        pub(super) fn picture_width(id: *const u8, id_len: usize) -> f64;
        pub(super) fn picture_height(id: *const u8, id_len: usize) -> f64;
    }
}

/// The canvas width of a text in a face at 100 pixels.
fn measure(text: &str, face: u32) -> f64 {
    // SAFETY: the address and length are those of a string that lives through the call, and JavaScript only reads it.
    unsafe { imports::measure(text.as_ptr(), text.len(), face) }
}

/// Starts loading a picture from its address.
fn load_picture(id: &str, src: &str) {
    // SAFETY: both strings live through the call, and JavaScript copies them out before it returns.
    unsafe { imports::picture(id.as_ptr(), id.len(), src.as_ptr(), src.len()) }
}

/// Zero until the picture has loaded.
fn picture_width(id: &str) -> f64 {
    // SAFETY: the string lives through the call, and JavaScript only reads it.
    unsafe { imports::picture_width(id.as_ptr(), id.len()) }
}

fn picture_height(id: &str) -> f64 {
    // SAFETY: the string lives through the call, and JavaScript only reads it.
    unsafe { imports::picture_height(id.as_ptr(), id.len()) }
}

/// The browser.
#[derive(Default)]
struct Browser {
    /// Pictures it has been given.
    pictures: HashSet<String>,
}

impl Host for Browser {
    fn measure(&mut self, text: &str, face: Face) -> f64 {
        measure(text, canvas_surface::face_number(face))
    }

    fn picture_size(&mut self, id: &str, src: &str) -> Option<Size> {
        if self.pictures.insert(id.to_owned()) {
            load_picture(id, src);
        }
        let width = picture_width(id);
        (width > 0.0).then(|| Size {
            w: width,
            h: picture_height(id),
        })
    }
}

/// What the handle that JavaScript holds points at.
struct Held {
    page: Page<Browser>,
    /// The text of the last answer.
    out: String,
    /// How long the last answer was: numbers of a frame, or bytes of a text.
    len: usize,
}

/// Room for a string that JavaScript will write and hand back.
#[unsafe(no_mangle)]
extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Takes back a string written into [`alloc`]'s room.
///
/// # Safety
/// `at` is what `alloc` returned when it was given `len`, and it has not been taken back before.
unsafe fn take(at: *mut u8, len: usize) -> String {
    let room = ptr::slice_from_raw_parts_mut(at, len);
    // SAFETY: the caller says that this is the boxed slice of `len` bytes that `alloc` let go of, and that nothing else
    // owns it. `alloc` filled it with zeros, so every byte is initialized.
    let bytes = unsafe { Box::from_raw(room) };
    String::from_utf8(bytes.into_vec()).unwrap_or_default()
}

/// The page behind a handle.
///
/// # Safety
/// `held` is null or what [`open`] returned, and no other reference to what it points at is in use.
unsafe fn borrow<'call>(held: *mut Held) -> &'call mut Held {
    // SAFETY: `open` made the pointer from a box that is never freed, and the caller says that the borrow is the only one.
    let held = unsafe { held.as_mut() };
    held.expect("JavaScript calls nothing when there is no diagram to open")
}

/// Opens a diagram. The icons come one to a line, name and path with a tab between. Null if it is not a diagram.
///
/// # Safety
/// Each of the three strings is what [`alloc`] returned when given the length that comes with it, and is not used again.
#[unsafe(no_mangle)]
unsafe extern "C" fn open(
    json: *mut u8,
    json_len: usize,
    list: *mut u8,
    list_len: usize,
    start: *mut u8,
    start_len: usize,
    w: f64,
    h: f64,
) -> *mut Held {
    // SAFETY: the caller says so of each pair.
    let json = unsafe { take(json, json_len) };
    // SAFETY: as above.
    let list = unsafe { take(list, list_len) };
    // SAFETY: as above.
    let start = unsafe { take(start, start_len) };
    // Kept for as long as the page is open.
    let list: &'static str = list.leak();
    icons::provide(
        list.lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(name, path)| Icon {
                name,
                path,
                words: "",
            })
            .collect(),
    );
    let Ok(diagram) = Diagram::from_json(&json) else {
        return ptr::null_mut();
    };
    let start = (!start.is_empty()).then_some(start.as_str());
    Box::into_raw(Box::new(Held {
        page: Page::new(diagram, Size { w, h }, start, Browser::default()),
        out: String::new(),
        len: 0,
    }))
}

/// Exports that act on the page.
macro_rules! on_page {
    ($($name:ident($page:ident $(, $a:ident: $t:ty)*) $(-> $r:ty)? $body:block)*) => {$(
        /// # Safety
        /// `held` is the handle from [`open`], and no other call is running.
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) $(-> $r)? {
            // SAFETY: the caller says what `borrow` asks for.
            let $page = &mut unsafe { borrow(held) }.page;
            $body
        }
    )*};
}

on_page! {
    set_dark(page, dark: u32) { page.set_dark(dark != 0) }
    fonts_changed(page) { page.fonts_changed() }
    resize(page, w: f64, h: f64) { page.resize(w, h) }
    show_tree(page, on: u32) { page.show_tree(on != 0) }
    pan(page, dx: f64, dy: f64) { page.pan(dx, dy) }
    zoom_at(page, x: f64, y: f64, z: f64) { page.zoom_at(x, y, z) }
    wheel(page, mode: u32, dx: f64, dy: f64, keys: u32, x: f64, y: f64) {
        page.wheel(Wheel {
            delta_mode: mode,
            delta_x: dx,
            delta_y: dy,
            ctrl: keys & 1 != 0,
            meta: keys & 2 != 0,
            shift: keys & 4 != 0,
        }, x, y);
    }
    fly(page, number: u32, calm: u32) -> u32 {
        let motion = if calm != 0 { Motion::Reduced } else { Motion::Animated };
        page.fly(number, motion).into()
    }
    tick(page, t: f64) -> u32 { page.tick(t).into() }
    select(page, number: u32) { page.select(number) }
    selection(page) -> u32 { page.selection() }
    selected(page) -> u32 { page.selected() }
    click(page, x: f64, y: f64, again: u32) -> u32 {
        page.click(x, y, if again == 0 { Click::Single } else { Click::Double })
    }
    root(page) -> u32 { page.root() }
    up(page, number: u32) -> u32 { page.up(number) }
    here(page) -> u32 { page.here() }
    twist(page, number: u32) { page.twist(number) }
    follow(page, number: u32) -> u32 { page.follow(number) }
    reveal_here(page) { page.reveal_here() }
    zoom_lg(page) -> f64 { page.zoom_lg() }
    width(page) -> f64 { page.view().w }
    height(page) -> f64 { page.view().h }
}

/// The frame, as the address of its numbers. [`out_len`] says how many there are.
///
/// # Safety
/// `held` is the handle from [`open`], and no other call is running.
#[unsafe(no_mangle)]
unsafe extern "C" fn paint(held: *mut Held) -> *const f64 {
    // SAFETY: the caller says what `borrow` asks for.
    let held = unsafe { borrow(held) };
    let list = held.page.paint();
    held.len = list.len();
    list.as_ptr()
}

/// The length of the last answer.
///
/// # Safety
/// `held` is the handle from [`open`], and no other call is running.
#[unsafe(no_mangle)]
unsafe extern "C" fn out_len(held: *mut Held) -> usize {
    // SAFETY: the caller says what `borrow` asks for.
    unsafe { borrow(held) }.len
}

fn answer(held: &mut Held, text: String) -> *const u8 {
    held.out = text;
    held.len = held.out.len();
    held.out.as_ptr()
}

macro_rules! ask {
    ($($name:ident($page:ident $(, $a:ident: $t:ty)*) $body:block)*) => {$(
        /// # Safety
        /// `held` is the handle from [`open`], and no other call is running. A string is as [`take`] asks.
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) -> *const u8 {
            // SAFETY: the caller says what `borrow` asks for.
            let held = unsafe { borrow(held) };
            let $page = &mut held.page;
            let text = $body;
            answer(held, text)
        }
    )*};
}

ask! {
    rect(page, number: u32) { page.rect(number).to_string() }
    details(page) { page.details().to_string() }
    tree(page) { page.tree().to_string() }
    links(page) { page.links().to_string() }
    crumbs(page) { page.crumbs().to_string() }
    tour(page) { page.tour().to_string() }
    state(page) { page.state() }
    search(page, at: *mut u8, len: usize) {
        // SAFETY: the caller of `search` says that this is a string from `alloc`, used once.
        let words = unsafe { take(at, len) };
        page.search(&words).to_string()
    }
}

/// The number of the box with this file id.
///
/// # Safety
/// `held` is the handle from [`open`], no other call is running, and the string is as [`take`] asks.
#[unsafe(no_mangle)]
unsafe extern "C" fn find(held: *mut Held, at: *mut u8, len: usize) -> u32 {
    // SAFETY: the caller says what `borrow` asks for.
    let held = unsafe { borrow(held) };
    // SAFETY: the caller says that this is a string from `alloc`, used once.
    let id = unsafe { take(at, len) };
    held.page.find(&id)
}
