//! The functions JavaScript calls, and the ones it provides. Plain numbers only, with strings as an address and a
//! length, so that a few lines of loader are enough. Built only for WebAssembly.

use std::collections::HashSet;

use infinigram_core::icons::{self, Icon};
use infinigram_core::model::Diagram;
use infinigram_draw::Face;
use infinigram_scene::Wheel;

use crate::page::Page;
use crate::surface::Host;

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
        let face = match face {
            Face::Sans => 0,
            Face::SansMedium => 1,
            Face::SansBold => 2,
            Face::Mono => 3,
            Face::MonoSemi => 4,
        };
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
    let Ok(d) = Diagram::from_json(&json) else {
        return std::ptr::null_mut();
    };
    let start = (!start.is_empty()).then_some(start.as_str());
    Box::into_raw(Box::new(Held {
        page: Page::new(d, (w, h), start, Browser::default()),
        out: String::new(),
        len: 0,
    }))
}

/// Exports that act on the page. The handle is what [`open`] gave; JavaScript makes one call at a time.
macro_rules! on_page {
    ($($name:ident($p:ident $(, $a:ident: $t:ty)*) $(-> $r:ty)? $body:block)*) => {$(
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) $(-> $r)? {
            // SAFETY: the handle from `open`, never freed, and no call runs inside another.
            let $p = unsafe { &mut (*held).page };
            $body
        }
    )*};
}

on_page! {
    set_dark(p, dark: u32) { p.set_dark(dark != 0) }
    fonts_changed(p) { p.fonts_changed() }
    resize(p, w: f64, h: f64) { p.resize(w, h) }
    show_tree(p, on: u32) { p.show_tree(on != 0) }
    pan(p, dx: f64, dy: f64) { p.pan(dx, dy) }
    zoom_at(p, x: f64, y: f64, z: f64) { p.zoom_at(x, y, z) }
    wheel(p, mode: u32, dx: f64, dy: f64, keys: u32, x: f64, y: f64) {
        p.wheel(Wheel {
            delta_mode: mode,
            delta_x: dx,
            delta_y: dy,
            ctrl: keys & 1 != 0,
            meta: keys & 2 != 0,
            shift: keys & 4 != 0,
        }, x, y)
    }
    fly(p, n: u32, calm: u32) -> u32 { p.fly(n, calm != 0).into() }
    tick(p, t: f64) -> u32 { p.tick(t).into() }
    select(p, n: u32) { p.select(n) }
    selection(p) -> u32 { p.selection() }
    selected(p) -> u32 { p.selected() }
    click(p, x: f64, y: f64, again: u32) -> u32 { p.click(x, y, again != 0) }
    root(p) -> u32 { p.root() }
    up(p, n: u32) -> u32 { p.up(n) }
    here(p) -> u32 { p.here() }
    twist(p, n: u32) { p.twist(n) }
    follow(p, n: u32) -> u32 { p.follow(n) }
    reveal_here(p) { p.reveal_here() }
    zoom_lg(p) -> f64 { p.zoom_lg() }
    width(p) -> f64 { p.view().w }
    height(p) -> f64 { p.view().h }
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
    ($($name:ident($p:ident $(, $a:ident: $t:ty)*) $body:block)*) => {$(
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(held: *mut Held $(, $a: $t)*) -> *const u8 {
            // SAFETY: as in `on_page`.
            let held = unsafe { &mut *held };
            let $p = &mut held.page;
            let text = $body;
            answer(held, text)
        }
    )*};
}

ask! {
    rect(p, n: u32) { p.rect(n).to_string() }
    details(p) { p.details().to_string() }
    tree(p) { p.tree().to_string() }
    links(p) { p.links().to_string() }
    crumbs(p) { p.crumbs().to_string() }
    tour(p) { p.tour().to_string() }
    state(p) { p.state() }
    search(p, at: *mut u8, len: usize) {
        // SAFETY: from `alloc`.
        let words = unsafe { take(at, len) };
        p.search(&words).to_string()
    }
}

/// The number of the box with this file id.
#[unsafe(no_mangle)]
unsafe extern "C" fn find(held: *mut Held, at: *mut u8, len: usize) -> u32 {
    // SAFETY: as in `on_page`, and the string is from `alloc`.
    unsafe { (*held).page.find(&take(at, len)) }
}
