//! Comparing pictures as an eye would: a line half a pixel further on is the same, a missing one is not.

use infinigram_gpu::Image;

/// Pixels that stand out in one picture and have nothing like them around the same place in the other.
pub(crate) struct Strangers {
    pub count: usize,
    /// The middle of them.
    pub middle: [u32; 2],
}

/// `by` is how far a channel may be off, of 255.
pub(crate) fn strangers(a: &Image, b: &Image, by: i32) -> Strangers {
    let mut found = 0;
    let mut sum = [0u64; 2];
    if (a.width, a.height) != (b.width, b.height) {
        return Strangers {
            count: usize::MAX,
            middle: [0, 0],
        };
    }
    let (w, h) = (a.width as usize, a.height as usize);
    let (pa, pb) = (over_grey(a), over_grey(b));
    // The least and most of each channel around a pixel.
    let near = |p: &[[i32; 3]], x: usize, y: usize| {
        let (mut lo, mut hi) = ([255; 3], [0; 3]);
        for v in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for u in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                for c in 0..3 {
                    lo[c] = lo[c].min(p[v * w + u][c]);
                    hi[c] = hi[c].max(p[v * w + u][c]);
                }
            }
        }
        (lo, hi)
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let far = (0..3).any(|c| (pa[i][c] - pb[i][c]).abs() > by);
            if !far {
                continue;
            }
            let odd = [(&pa, &pb), (&pb, &pa)].iter().any(|(p, q)| {
                let (lo, hi) = near(q, x, y);
                (0..3).any(|c| p[i][c] < lo[c] - by || p[i][c] > hi[c] + by)
            });
            if odd {
                found += 1;
                sum = [sum[0] + x as u64, sum[1] + y as u64];
            }
        }
    }
    let n = found.max(1) as u64;
    Strangers {
        count: found,
        middle: [(sum[0] / n) as u32, (sum[1] / n) as u32],
    }
}

/// On a grey ground, so that see-through and black differ.
fn over_grey(p: &Image) -> Vec<[i32; 3]> {
    p.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, a]| {
            let a = i32::from(a);
            [r, g, b].map(|c| (i32::from(c) * a + 128 * (255 - a)) / 255)
        })
        .collect()
}

/// A picture `k` times smaller, each pixel the mean of those it stands for.
pub(crate) fn shrunk(p: &Image, k: u32) -> Image {
    let (w, h) = (p.width / k, p.height / k);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for v in 0..k {
                for u in 0..k {
                    let [r, g, b, a] = p.pixel(x * k + u, y * k + v).map(u32::from);
                    sum = [sum[0] + r * a, sum[1] + g * a, sum[2] + b * a, sum[3] + a];
                }
            }
            let a = sum[3].max(1);
            rgba.extend([sum[0] / a, sum[1] / a, sum[2] / a, sum[3] / (k * k)].map(|v| v as u8));
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}
