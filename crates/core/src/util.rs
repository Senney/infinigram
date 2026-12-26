//! Small sums used by several parts.

/// `v`, kept between `a` and `b`. Unlike `f64::clamp`, it does not mind when `b` is below `a`.
#[must_use]
pub fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

/// The value the fraction `t` of the way from `a` to `b`.
#[must_use]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// An ease in and out from 0 to 1.
#[must_use]
pub fn smooth(t: f64) -> f64 {
    let t = clamp(t, 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
