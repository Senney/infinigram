//! Breaking text into lines and cutting it short, kept from frame to frame. Zooming scales the text and the room for it
//! alike, so an answer holds for a whole range of room per pixel of text size.

use std::collections::HashMap;
use std::mem;
use std::sync::Arc;

use infinigram_draw::{Face, Ruler};

/// A text size with one decimal, as a canvas font is set: `+px.toFixed(1)`.
pub(crate) fn round1(px: f64) -> f64 {
    let tens = px * 10.0;
    // Next to a tie, only the exact digits say which way it goes.
    if (tens - tens.floor() - 0.5).abs() < 1e-6 {
        let tie = px * 4.0;
        if tie == tie.trunc() && (tie as i64) % 2 != 0 {
            return (tens.abs() + 0.5).floor().copysign(px) / 10.0;
        }
        return format!("{px:.1}").parse().unwrap_or(px);
    }
    tens.round() / 10.0
}

/// A range of room per pixel of text size that gives one answer: from `lo` up to, not including, `hi`.
#[derive(Clone, Copy, Debug)]
struct Span {
    lo: f64,
    hi: f64,
}

impl Span {
    const ALL: Self = Self {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    };

    fn holds(self, v: f64) -> bool {
        v >= self.lo && v < self.hi
    }
}

/// Measures, and notes what range of rooms would have answered the same.
struct Fits<'ruler, R: Ruler + ?Sized> {
    ruler: &'ruler mut R,
    face: Face,
    px: f64,
    width: f64,
    span: Span,
}

impl<R: Ruler + ?Sized> Fits<'_, R> {
    fn fits(&mut self, text: &str) -> bool {
        let measured = self.ruler.width(text, self.face, self.px);
        if measured <= self.width {
            self.span.lo = self.span.lo.max(measured / self.px);
            true
        } else {
            self.span.hi = self.span.hi.min(measured / self.px);
            false
        }
    }
}

/// Where to break a word that is wider than the room by itself: after as many characters as fit, but one at least.
fn longest<R: Ruler + ?Sized>(word: &str, fits: &mut Fits<'_, R>) -> usize {
    let ends: Vec<usize> = word.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let (mut low, mut high) = (0, ends.len().saturating_sub(1));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits.fits(&word[..ends[mid]]) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    ends.get(low).copied().unwrap_or(0)
}

/// The lines of a wrapped text.
pub(crate) type Lines = Arc<[Box<str>]>;

fn wrap<R: Ruler + ?Sized>(text: &str, max: usize, fits: &mut Fits<'_, R>) -> Vec<Box<str>> {
    let mut lines: Vec<Box<str>> = Vec::new();
    let mut line = String::new();
    let mut next = String::new();
    for paragraph in text.split('\n') {
        line.clear();
        // Runs of spaces part the words, and those at either end leave an empty word there.
        let mut words = paragraph.split(' ');
        let first = words.next().unwrap_or_default();
        let mut rest = words.peekable();
        let mut pending = Some(first);
        while let Some(word_left) = pending {
            next.clear();
            if !line.is_empty() {
                next.push_str(&line);
                next.push(' ');
            }
            next.push_str(word_left);
            if fits.fits(&next) {
                mem::swap(&mut line, &mut next);
            } else {
                if !line.is_empty() {
                    lines.push(line.as_str().into());
                }
                let mut word_left = word_left;
                while lines.len() < max && !fits.fits(word_left) {
                    let (head, tail) = word_left.split_at(longest(word_left, fits));
                    if tail.is_empty() {
                        break;
                    }
                    lines.push(head.into());
                    word_left = tail;
                }
                line.clear();
                line.push_str(word_left);
            }
            pending = loop {
                match rest.next() {
                    Some("") if rest.peek().is_some() => {}
                    other => break other,
                }
            };
        }
        lines.push(line.as_str().into());
        if lines.len() >= max {
            break;
        }
    }
    lines.truncate(max);
    lines
}

/// The longest start of a text that fits with `…` after it, or all of it.
fn cut<R: Ruler + ?Sized>(text: &str, fits: &mut Fits<'_, R>) -> Option<String> {
    if fits.fits(text) {
        return None;
    }
    // Lengths are counted in UTF-16 units, as the TypeScript app counts them.
    let long: usize = text.chars().map(char::len_utf16).sum();
    let head = |units: usize| {
        let mut used = 0;
        let end = text
            .char_indices()
            .find(|(_, character)| {
                used += character.len_utf16();
                used > units
            })
            .map_or(text.len(), |(i, _)| i);
        &text[..end]
    };
    let mut tried = String::new();
    let (mut low, mut high) = (0, long);
    while low < high {
        let mid = (low + high + 1) >> 1;
        tried.clear();
        tried.push_str(head(mid));
        tried.push('…');
        if fits.fits(&tried) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    Some(format!("{}…", head(low)))
}

/// A face at a size.
#[derive(Clone, Copy)]
pub(crate) struct Font {
    pub(crate) face: Face,
    pub(crate) px: f64,
}

/// The lines of one text, kept with what they hold for.
#[derive(Debug)]
struct Wrapped {
    /// The most lines asked for.
    max: usize,
    span: Span,
    lines: Lines,
}

/// How one text was cut short, and for what rooms. `None` when all of it fits.
#[derive(Debug)]
struct Cut {
    span: Span,
    short: Option<Arc<str>>,
}

/// Answers kept for one face, by text.
type ByText<T> = HashMap<Box<str>, Vec<T>>;

/// Answers kept by text and face.
#[derive(Default, Debug)]
pub(crate) struct TextCache {
    wraps: [ByText<Wrapped>; 5],
    cuts: [ByText<Cut>; 5],
    size: usize,
}

/// Answers kept for one text, such as one for each size tried on a sticky note.
const EACH: usize = 12;
/// Answers kept in all.
const MOST: usize = 40_000;

fn face_index(face: Face) -> usize {
    match face {
        Face::Sans => 0,
        Face::SansMedium => 1,
        Face::SansBold => 2,
        Face::Mono => 3,
        Face::MonoSemi => 4,
    }
}

impl TextCache {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    fn room(&mut self) {
        if self.size >= MOST {
            self.clear();
        }
        self.size += 1;
    }

    /// `text` in lines no wider than `width`, `max` at most. A word wider than that, such as an address, goes on in the next
    /// line.
    pub(crate) fn wrap<R: Ruler + ?Sized>(
        &mut self,
        ruler: &mut R,
        text: &str,
        Font { face, px }: Font,
        width: f64,
        max: usize,
    ) -> Lines {
        let i = face_index(face);
        let ratio = width / px;
        if let Some(found) = self.wraps[i].get(text).and_then(|list| {
            list.iter()
                .find(|kept| kept.max == max && kept.span.holds(ratio))
        }) {
            return Arc::clone(&found.lines);
        }
        let mut fits = Fits {
            ruler,
            face,
            px,
            width,
            span: Span::ALL,
        };
        let lines: Lines = wrap(text, max, &mut fits).into();
        let span = fits.span;
        self.room();
        let list = self.wraps[i].entry(text.into()).or_default();
        if list.len() >= EACH {
            list.remove(0);
        }
        list.push(Wrapped {
            max,
            span,
            lines: Arc::clone(&lines),
        });
        lines
    }

    /// `text` cut short to fit in `width`, or `None` when all of it fits.
    pub(crate) fn cut<R: Ruler + ?Sized>(
        &mut self,
        ruler: &mut R,
        text: &str,
        Font { face, px }: Font,
        width: f64,
    ) -> Option<Arc<str>> {
        let i = face_index(face);
        let ratio = width / px;
        if let Some(found) = self.cuts[i]
            .get(text)
            .and_then(|list| list.iter().find(|kept| kept.span.holds(ratio)))
        {
            return found.short.clone();
        }
        let mut fits = Fits {
            ruler,
            face,
            px,
            width,
            span: Span::ALL,
        };
        let short: Option<Arc<str>> = cut(text, &mut fits).map(Into::into);
        let span = fits.span;
        self.room();
        let list = self.cuts[i].entry(text.into()).or_default();
        if list.len() >= EACH {
            list.remove(0);
        }
        list.push(Cut {
            span,
            short: short.clone(),
        });
        short
    }
}
