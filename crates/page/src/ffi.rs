//! The functions JavaScript calls, and the ones it provides. Plain numbers only, with strings as an address and a
//! length, so that a few lines of loader are enough. Built only for WebAssembly.

use std::collections::HashSet;

use infinigram_core::icons::{self, Icon};
use infinigram_core::model::Diagram;
use infinigram_draw::Face;
use infinigram_scene::Wheel;

use crate::canvas_surface::{self, Host};
use crate::page::Page;

mod js {
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        pub fn measure(at: *const u8, len: usize, face: u32) -> f64;
        pub fn picture(id: *const u8, id_len: usize, src: *const u8, src_len: usize);
        pub fn picture_width(id: *const u8, id_len: usize) -> f64;
        pub fn picture_height(id: *const u8, id_len: usize) -> f64;
    }
}

/// The browser.
#[derive(Default)]
struct Browser {
    /// Pictures it has been given.
    pictures: HashSet<String>,
}

impl Host for Browser {
    fn measure(&mut self, text: &str, face: Face) -> f64 {
        let face = canvas_surface::face_number(face);
        // SAFETY: the string is alive for the call, and JavaScript only reads it.
        unsafe { js::measure(text.as_ptr(), text.len(), face) }
    }

    fn picture_size(&mut self, id: &str, src: &str) -> Option<(f64, f64)> {
        // SAFETY: as above, for both strings.
        unsafe {
            if self.pictures.insert(id.to_owned()) {
                js::picture(id.as_ptr(), id.len(), src.as_ptr(), src.len());
            }
            let w = js::picture_width(id.as_ptr(), id.len());
            (w > 0.0).then(|| (w, js::picture_height(id.as_ptr(), id.len())))
        }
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
/// `at` and `len` are what `alloc` gave and was given, and are used once.
unsafe fn take(at: *mut u8, len: usize) -> String {
    // SAFETY: the box that `alloc` let go of.
    let bytes = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) };
    String::from_utf8(bytes.into_vec()).unwrap_or_default()
}

/// Opens a diagram. The icons come one to a line, name and path with a tab between. Null if it is not a diagram.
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
    // SAFETY: each pair comes from `alloc`.
    let (json, list, start) = unsafe {
        (
            take(json, json_len),
            take(list, list_len),
            take(start, start_len),
        )
    };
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
        return std::ptr::null_mut();
    };
    let start = (!start.is_empty()).then_some(start.as_str());
    Box::into_raw(Box::new(Held {
        page: Page::new(diagram, (w, h), start, Browser::default()),
        out: String::new(),
        len: 0,
    }))
}

/// Exports that act on the page. The handle is what [`open`] gave; JavaScript makes one call at a time.
macro_rules! on_page {
    ($($name:ident($page:ident $(, $a:ident: $t:ty)*) $(-> $r:ty)? $body:block)*) => {$(
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) $(-> $r)? {
            // SAFETY: the handle from `open`, never freed, and no call runs inside another.
            let $page = unsafe { &mut (*held).page };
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
        }, x, y)
    }
    fly(page, number: u32, calm: u32) -> u32 { page.fly(number, calm != 0).into() }
    tick(page, t: f64) -> u32 { page.tick(t).into() }
    select(page, number: u32) { page.select(number) }
    selection(page) -> u32 { page.selection() }
    selected(page) -> u32 { page.selected() }
    click(page, x: f64, y: f64, again: u32) -> u32 { page.click(x, y, again != 0) }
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
#[unsafe(no_mangle)]
unsafe extern "C" fn paint(held: *mut Held) -> *const f64 {
    // SAFETY: as in `on_page`.
    let held = unsafe { &mut *held };
    let list = held.page.paint();
    held.len = list.len();
    list.as_ptr()
}

/// The length of the last answer.
#[unsafe(no_mangle)]
unsafe extern "C" fn out_len(held: *mut Held) -> usize {
    // SAFETY: as in `on_page`.
    unsafe { (*held).len }
}

fn answer(held: &mut Held, text: String) -> *const u8 {
    held.out = text;
    held.len = held.out.len();
    held.out.as_ptr()
}

macro_rules! ask {
    ($($name:ident($page:ident $(, $a:ident: $t:ty)*) $body:block)*) => {$(
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) -> *const u8 {
            // SAFETY: as in `on_page`.
            let held = unsafe { &mut *held };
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
        // SAFETY: from `alloc`.
        let words = unsafe { take(at, len) };
        page.search(&words).to_string()
    }
}

/// The number of the box with this file id.
#[unsafe(no_mangle)]
unsafe extern "C" fn find(held: *mut Held, at: *mut u8, len: usize) -> u32 {
    // SAFETY: as in `on_page`, and the string is from `alloc`.
    unsafe { (*held).page.find(&take(at, len)) }
}
