//! Rectangles by the cells of the screen they touch, so that a label is compared only with what is near it.

use infinigram_draw::Rect;

const CELL: f64 = 48.0;
const NONE: u32 = u32::MAX;

/// Lists of item numbers for the cells of a screen. What lies outside counts for the cells at the edge, so two
/// rectangles that overlap always share a cell.
#[derive(Default)]
pub(crate) struct Grid {
    cols: usize,
    rows: usize,
    heads: Vec<u32>,
    /// An item, and the next one of the same cell.
    links: Vec<(u32, u32)>,
}

impl Grid {
    pub fn clear(&mut self, w: f64, h: f64) {
        self.cols = ((w / CELL) as usize).clamp(1, 256);
        self.rows = ((h / CELL) as usize).clamp(1, 256);
        self.heads.clear();
        self.heads.resize(self.cols * self.rows, NONE);
        self.links.clear();
    }

    /// The first and last column and row that a rectangle touches.
    fn cells(&self, r: Rect) -> (usize, usize, usize, usize) {
        // A cast from a float stops at the ends of the range, and gives 0 for what is no number.
        let col = |x: f64| ((x / CELL) as usize).min(self.cols - 1);
        let row = |y: f64| ((y / CELL) as usize).min(self.rows - 1);
        (col(r.x), col(r.x + r.w), row(r.y), row(r.y + r.h))
    }

    pub fn insert(&mut self, r: Rect, item: u32) {
        let (a, b, c, d) = self.cells(r);
        for y in c..=d {
            for x in a..=b {
                let at = y * self.cols + x;
                self.links.push((item, self.heads[at]));
                self.heads[at] = (self.links.len() - 1) as u32;
            }
        }
    }

    /// Calls `f` with the items near a rectangle, some more than once, until it answers true.
    pub fn any(&self, r: Rect, mut f: impl FnMut(u32) -> bool) -> bool {
        let (a, b, c, d) = self.cells(r);
        for y in c..=d {
            for x in a..=b {
                let mut at = self.heads[y * self.cols + x];
                while at != NONE {
                    let (item, next) = self.links[at as usize];
                    if f(item) {
                        return true;
                    }
                    at = next;
                }
            }
        }
        false
    }
}
