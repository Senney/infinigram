//! Rectangles by the cells of the screen they touch, so that a label is compared only with what is near it.

use infinigram_draw::Rect;

const CELL: f64 = 48.0;
const NONE: u32 = u32::MAX;

/// An item of a cell's list.
#[derive(Clone, Copy, Debug)]
struct Link {
    item: u32,
    /// The next one of the same cell, or [`NONE`].
    next: u32,
}

/// The first and last column and row that a rectangle touches.
struct Cells {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

/// Lists of item numbers for the cells of a screen. What lies outside counts for the cells at the edge, so two
/// rectangles that overlap always share a cell.
#[derive(Default, Debug)]
pub(crate) struct Grid {
    cols: usize,
    rows: usize,
    heads: Vec<u32>,
    links: Vec<Link>,
}

impl Grid {
    pub(crate) fn clear(&mut self, w: f64, h: f64) {
        self.cols = ((w / CELL) as usize).clamp(1, 256);
        self.rows = ((h / CELL) as usize).clamp(1, 256);
        self.heads.clear();
        self.heads.resize(self.cols * self.rows, NONE);
        self.links.clear();
    }

    fn cells(&self, r: Rect) -> Cells {
        // A cast from a float stops at the ends of the range, and gives 0 for what is no number.
        let col = |x: f64| ((x / CELL) as usize).min(self.cols - 1);
        let row = |y: f64| ((y / CELL) as usize).min(self.rows - 1);
        Cells {
            left: col(r.x),
            right: col(r.x + r.w),
            top: row(r.y),
            bottom: row(r.y + r.h),
        }
    }

    pub(crate) fn insert(&mut self, r: Rect, item: u32) {
        let cells = self.cells(r);
        for y in cells.top..=cells.bottom {
            for x in cells.left..=cells.right {
                let at = y * self.cols + x;
                self.links.push(Link {
                    item,
                    next: self.heads[at],
                });
                self.heads[at] = (self.links.len() - 1) as u32;
            }
        }
    }

    /// Calls `accepts` with the items near a rectangle, some more than once, until it answers true.
    pub(crate) fn any(&self, r: Rect, mut accepts: impl FnMut(u32) -> bool) -> bool {
        let cells = self.cells(r);
        for y in cells.top..=cells.bottom {
            for x in cells.left..=cells.right {
                let mut at = self.heads[y * self.cols + x];
                while at != NONE {
                    let Link { item, next } = self.links[at as usize];
                    if accepts(item) {
                        return true;
                    }
                    at = next;
                }
            }
        }
        false
    }
}
