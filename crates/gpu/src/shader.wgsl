// Every instance is one thing to draw. Its kind decides what the other numbers mean; see recorder.rs.
// Positions are physical pixels from the top left of the frame. Edges are softened from the distance to them.

const RECT: u32 = 0u;
const ELLIPSE: u32 = 1u;
const CYLINDER: u32 = 2u;
const LID: u32 = 3u;
const LINE: u32 = 4u;
const ARC: u32 = 5u;
const POLY: u32 = 6u;
const MASK: u32 = 7u;
const COLOR: u32 = 8u;
const IMAGE: u32 = 9u;
const TRIANGLE: u32 = 10u;

struct Frame {
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var masks: texture_2d_array<f32>;
@group(0) @binding(2) var colors: texture_2d_array<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;
@group(1) @binding(0) var picture: texture_2d<f32>;

struct Instance {
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) aux: u32,
    @location(4) kind: u32,
    @location(5) clip: vec4<i32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat, either) a: vec4<f32>,
    @location(2) @interpolate(flat, either) b: vec4<f32>,
    @location(3) @interpolate(flat, either) color: vec4<f32>,
    @location(4) @interpolate(flat, either) aux: u32,
    @location(5) @interpolate(flat, either) kind: u32,
    @location(6) @interpolate(flat, either) clip: vec4<f32>,
    @location(7) cover: f32,
}

// The direction packed as a 16-bit fraction of a turn. Exactly level or upright stays exact.
fn direction(packed: u32) -> vec2<f32> {
    let angle = f32(packed & 0xffffu) * (6.283185307179586 / 65536.0);
    let d = vec2<f32>(cos(angle), sin(angle));
    return select(d, vec2<f32>(0.0), abs(d) < vec2<f32>(0.0001));
}

fn arc_center(first: vec2<f32>, last: vec2<f32>, side: u32) -> vec2<f32> {
    let h = (last - first) * 0.5;
    let n = vec2<f32>(-h.y, h.x);
    return first + h + select(-n, n, side != 0u);
}

// How far a line piece reaches past an end that meets another piece.
fn overhang(half: f32, along: vec2<f32>, joint: vec2<f32>) -> f32 {
    let c = clamp(abs(dot(along, joint)), 0.1, 1.0);
    return half * sqrt(1.0 - c * c) / c;
}

@vertex
fn vs(@builtin(vertex_index) index: u32, i: Instance) -> Varying {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let corner = corners[index];
    let shape = i.kind & 15u;
    let extra = i.kind >> 8u;
    var lo = i.a.xy;
    var hi = i.a.zw;
    var p = vec2<f32>(0.0);
    var cover = 1.0;
    var boxed = true;
    switch shape {
        case RECT, ELLIPSE, CYLINDER, LID: {
            let pad = i.b.y + 1.0;
            lo -= vec2<f32>(pad);
            hi += vec2<f32>(pad);
        }
        case LINE: {
            boxed = false;
            let delta = i.a.zw - i.a.xy;
            let length = length(delta);
            var d = vec2<f32>(1.0, 0.0);
            if length > 0.0001 {
                d = delta / length;
            }
            let n = vec2<f32>(-d.y, d.x);
            let half = i.b.x;
            var ext0 = 1.0;
            var ext1 = 1.0;
            if (i.kind & 32u) != 0u {
                ext0 = half + 1.0;
                ext1 = half + 1.0;
            }
            if (i.kind & 16u) != 0u {
                ext0 = max(ext0, overhang(half, d, direction(i.aux)) + 1.0);
            }
            if (i.kind & 64u) != 0u {
                ext1 = max(ext1, overhang(half, d, direction(i.aux >> 16u)) + 1.0);
            }
            let end = select(i.a.zw + d * ext1, i.a.xy - d * ext0, corner.x == 0.0);
            p = end + n * (half + 1.0) * (corner.y * 2.0 - 1.0);
        }
        case ARC: {
            let center = arc_center(i.a.xy, i.a.zw, extra & 1u);
            let turn = i.a.xy + i.a.zw - center;
            let pad = vec2<f32>(i.b.x + 1.0);
            lo = min(min(i.a.xy, i.a.zw), turn) - pad;
            hi = max(max(i.a.xy, i.a.zw), turn) + pad;
        }
        case POLY: {
            let half = f32(extra & 0xffffu) / 256.0;
            let pad = vec2<f32>(half * f32(max((extra >> 20u) & 15u, 1u)) + 1.0);
            lo = min(min(i.a.xy, i.a.zw), min(i.b.xy, i.b.zw)) - pad;
            hi = max(max(i.a.xy, i.a.zw), max(i.b.xy, i.b.zw)) + pad;
        }
        case TRIANGLE: {
            boxed = false;
            var points = array<vec2<f32>, 3>(i.a.xy, i.a.zw, i.b.xy);
            let at = min(index, 2u);
            p = points[at];
            cover = f32((extra >> (at * 8u)) & 255u) / 255.0;
        }
        default: {}
    }
    if boxed {
        p = mix(lo, hi, corner);
    }
    var out: Varying;
    out.position = vec4<f32>(p.x / frame.size.x * 2.0 - 1.0, 1.0 - p.y / frame.size.y * 2.0, 0.0, 1.0);
    out.p = p;
    out.a = i.a;
    out.b = i.b;
    out.color = i.color;
    out.aux = i.aux;
    out.kind = i.kind;
    out.clip = vec4<f32>(i.clip) * 0.25;
    out.cover = cover;
    return out;
}

// Coverage of a pixel whose centre is this far outside an edge.
fn cov(d: f32) -> f32 {
    return clamp(0.5 - d, 0.0, 1.0);
}

// Coverage of a pixel by what lies between two parallel edges.
fn slab(x: f32, lo: f32, hi: f32) -> f32 {
    return max(clamp(x - lo + 0.5, 0.0, 1.0) - clamp(x - hi + 0.5, 0.0, 1.0), 0.0);
}

fn round_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn ellipse(p: vec2<f32>, r: vec2<f32>) -> f32 {
    let radii = max(r, vec2<f32>(0.001));
    let k0 = length(p / radii);
    let k1 = length(p / (radii * radii));
    if k1 < 0.000001 {
        return -min(radii.x, radii.y);
    }
    return k0 * (k0 - 1.0) / k1;
}

// Distance round a rounded box from where its top edge starts, clockwise, as a canvas dashes it.
fn perimeter(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let w = half.x - r;
    let h = half.y - r;
    let quarter = 1.5707963267948966 * r;
    let q = abs(p) - vec2<f32>(w, h);
    if r > 0.0 && q.x > 0.0 && q.y > 0.0 {
        if p.x >= 0.0 && p.y < 0.0 {
            return 2.0 * w + r * atan2(q.x, q.y);
        }
        if p.x >= 0.0 {
            return 2.0 * w + quarter + 2.0 * h + r * atan2(q.y, q.x);
        }
        if p.y >= 0.0 {
            return 4.0 * w + 2.0 * h + 2.0 * quarter + r * atan2(q.x, q.y);
        }
        return 4.0 * w + 4.0 * h + 3.0 * quarter + r * atan2(q.y, q.x);
    }
    if half.y - abs(p.y) < half.x - abs(p.x) {
        if p.y < 0.0 {
            return p.x + w;
        }
        return 2.0 * w + 2.0 * quarter + 2.0 * h + (w - p.x);
    }
    if p.x >= 0.0 {
        return 2.0 * w + quarter + (p.y + h);
    }
    return 4.0 * w + 2.0 * h + 3.0 * quarter + (h - p.y);
}

fn dashes(s: f32, on: f32, gap: f32) -> f32 {
    if gap <= 0.0 {
        return 1.0;
    }
    let period = on + gap;
    let m = s - floor(s / period) * period;
    var inside = min(m, on - m);
    if m >= on {
        inside = -min(m - on, period - m);
    }
    return clamp(inside + 0.5, 0.0, 1.0);
}

struct Paint {
    fill: f32,
    stroke: f32,
}

fn boxed_paint(shape: u32, kind: u32, q: vec2<f32>, a: vec4<f32>, b: vec4<f32>) -> Paint {
    let center = (a.xy + a.zw) * 0.5;
    let half = (a.zw - a.xy) * 0.5;
    let p = q - center;
    let radius = b.x;
    let width = b.y;
    var out = Paint(0.0, 0.0);
    var sd = 0.0;
    if shape == RECT && radius <= 0.0 {
        // Exact for square corners, however small the box.
        out.fill = slab(q.x, a.x, a.z) * slab(q.y, a.y, a.w);
        if width > 0.0 {
            var outer = slab(q.x, a.x - width, a.z + width) * slab(q.y, a.y - width, a.w + width);
            if (kind & 16u) != 0u {
                outer = cov(round_box(p, half + vec2<f32>(width), width));
            }
            let inner = slab(q.x, a.x + width, a.z - width) * slab(q.y, a.y + width, a.w - width);
            out.stroke = max(outer - inner, 0.0) * dashes(perimeter(p, half, 0.0), b.z, b.w);
        }
        return out;
    }
    switch shape {
        case RECT: {
            sd = round_box(p, half, radius);
        }
        case ELLIPSE, LID: {
            sd = ellipse(p, half);
        }
        default: {
            // A cylinder: straight sides, closed by half an ellipse above and below.
            let lid = radius;
            let top = a.y + lid;
            let bottom = a.w - lid;
            sd = abs(p.x) - half.x;
            if q.y < top {
                sd = ellipse(vec2<f32>(p.x, q.y - top), vec2<f32>(half.x, lid));
            } else if q.y > bottom {
                sd = ellipse(vec2<f32>(p.x, q.y - bottom), vec2<f32>(half.x, lid));
            }
        }
    }
    out.fill = cov(sd);
    if width > 0.0 {
        out.stroke = max(cov(sd - width) - cov(sd + width), 0.0);
        if shape == RECT {
            out.stroke *= dashes(perimeter(p, half, radius), b.z, b.w);
        }
    }
    if shape == LID {
        out.fill = 0.0;
        out.stroke *= clamp(q.y - center.y + 0.5, 0.0, 1.0);
    }
    return out;
}

fn line_cover(kind: u32, q: vec2<f32>, a: vec4<f32>, b: vec4<f32>, aux: u32) -> f32 {
    let delta = a.zw - a.xy;
    let length_ = length(delta);
    var d = vec2<f32>(1.0, 0.0);
    if length_ > 0.0001 {
        d = delta / length_;
    }
    let half = b.x;
    let t = dot(q - a.xy, d);
    let s = dot(q - a.xy, vec2<f32>(-d.y, d.x));
    var across = slab(s, -half, half);
    var along = 1.0;
    let joint0 = (kind & 16u) != 0u;
    let round0 = (kind & 32u) != 0u;
    let joint1 = (kind & 64u) != 0u;
    let round1 = (kind & 128u) != 0u;
    // At a joint each piece takes exactly its own side. Both work it out from the same numbers.
    if joint0 && dot(q - a.xy, direction(aux)) < 0.0 {
        return 0.0;
    }
    if joint1 && dot(q - a.zw, direction(aux >> 16u)) >= 0.0 {
        return 0.0;
    }
    if round0 && t < 0.0 {
        across = slab(length(q - a.xy), -half, half);
    } else if !joint0 && !round0 {
        along -= 1.0 - clamp(t + 0.5, 0.0, 1.0);
    }
    if round1 && t > length_ {
        across = slab(length(q - a.zw), -half, half);
    } else if !joint1 && !round1 {
        along -= 1.0 - clamp(length_ - t + 0.5, 0.0, 1.0);
    }
    return across * max(along, 0.0) * dashes(b.w + t, b.y, b.z);
}

fn arc_cover(kind: u32, q: vec2<f32>, a: vec4<f32>, b: vec4<f32>, aux: u32) -> f32 {
    let center = arc_center(a.xy, a.zw, (kind >> 8u) & 1u);
    let start = a.xy - center;
    let end = a.zw - center;
    let turn = sign(start.x * end.y - start.y * end.x);
    let radius = length(start);
    let p = q - center;
    let half = b.x;
    var cover = slab(length(p) - radius, -half, half);
    // The directions of travel at the two ends.
    let tangent0 = vec2<f32>(-start.y, start.x) * turn / max(radius, 0.0001);
    let tangent1 = vec2<f32>(-end.y, end.x) * turn / max(radius, 0.0001);
    if (kind & 16u) != 0u {
        if dot(q - a.xy, direction(aux)) < 0.0 {
            return 0.0;
        }
    } else {
        cover *= clamp(dot(q - a.xy, tangent0) + 0.5, 0.0, 1.0);
    }
    if (kind & 64u) != 0u {
        if dot(q - a.zw, direction(aux >> 16u)) >= 0.0 {
            return 0.0;
        }
    } else {
        cover *= clamp(0.5 - dot(q - a.zw, tangent1), 0.0, 1.0);
    }
    let angle = atan2((start.x * p.y - start.y * p.x) * turn, dot(start, p));
    return cover * dashes(b.w + radius * angle, b.y, b.z);
}

fn polygon_paint(kind: u32, q: vec2<f32>, a: vec4<f32>, b: vec4<f32>) -> Paint {
    var v = array<vec2<f32>, 4>(a.xy, a.zw, b.xy, b.zw);
    let extra = kind >> 8u;
    let half = f32(extra & 0xffffu) / 256.0;
    let cuts = (extra >> 16u) & 15u;
    var fill = 1.0;
    var outer = 1.0;
    var inner = 1.0;
    var furthest = -100000.0;
    var nearest = 100000.0;
    for (var i = 0u; i < 4u; i++) {
        let p0 = v[i];
        let e = v[(i + 1u) % 4u] - p0;
        let size = length(e);
        if size < 0.0001 {
            continue;
        }
        let n = vec2<f32>(e.y, -e.x) / size;
        let d = dot(q - p0, n);
        if (cuts & (1u << i)) != 0u {
            // Inside a larger shape: the pixel goes wholly to one side.
            if d > 0.0 || (d == 0.0 && (n.y < 0.0 || (n.y == 0.0 && n.x < 0.0))) {
                return Paint(0.0, 0.0);
            }
            continue;
        }
        fill *= cov(d);
        outer *= cov(d - half);
        inner *= cov(d + half);
        furthest = max(furthest, d);
        let t = clamp(dot(q - p0, e) / (size * size), 0.0, 1.0);
        nearest = min(nearest, length(q - p0 - e * t));
    }
    if (kind & 16u) != 0u && furthest > 0.0 {
        outer = cov(nearest - half);
    }
    return Paint(fill, select(0.0, max(outer - inner, 0.0), half > 0.0));
}

// Browsers do not blend letter edges quite evenly: dark text comes out a little heavier, light text a little thinner.
const DARK_TEXT: f32 = 0.98;
const LIGHT_TEXT: f32 = 0.87;

fn text_weight(cover: f32, color: vec3<f32>) -> f32 {
    let light = dot(color, vec3<f32>(0.299, 0.587, 0.114));
    return pow(cover, mix(DARK_TEXT, LIGHT_TEXT, light));
}

fn atlas_point(kind: u32, q: vec2<f32>, a: vec4<f32>, b: vec4<f32>) -> vec2<f32> {
    let rotated = (kind & 16u) != 0u;
    if (kind & 32u) == 0u {
        // Made for exactly these pixels.
        if rotated {
            return b.xy + vec2<f32>(a.w - q.y, q.x - a.x);
        }
        return b.xy + (q - a.xy);
    }
    let f = (q - a.xy) / (a.zw - a.xy);
    if rotated {
        return b.xy + vec2<f32>(1.0 - f.y, f.x) * b.zw;
    }
    return b.xy + f * b.zw;
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
    // The pixel's centre. Taken from the position so that pieces that meet agree exactly.
    let q = floor(in.p) + vec2<f32>(0.5);
    var clip = 1.0;
    if in.clip.z > -8000.0 {
        clip = slab(q.x, in.clip.x, in.clip.z) * slab(q.y, in.clip.y, in.clip.w);
    }
    if clip <= 0.0 {
        return vec4<f32>(0.0);
    }
    let shape = in.kind & 15u;
    var color = in.color;
    var second = vec4<f32>(0.0);
    var paint = Paint(0.0, 0.0);
    switch shape {
        case RECT, ELLIPSE, CYLINDER, LID: {
            paint = boxed_paint(shape, in.kind, q, in.a, in.b);
            second = unpack4x8unorm(in.aux);
        }
        case LINE: {
            paint.fill = line_cover(in.kind, q, in.a, in.b, in.aux);
        }
        case ARC: {
            paint.fill = arc_cover(in.kind, q, in.a, in.b, in.aux);
        }
        case POLY: {
            paint = polygon_paint(in.kind, q, in.a, in.b);
            second = unpack4x8unorm(in.aux);
        }
        case MASK: {
            let at = atlas_point(in.kind, q, in.a, in.b);
            let layer = i32(in.kind >> 8u);
            var cover = 0.0;
            if (in.kind & 32u) == 0u {
                cover = textureLoad(masks, vec2<i32>(floor(at)), layer, 0).r;
            } else {
                let size = vec2<f32>(textureDimensions(masks));
                cover = textureSampleLevel(masks, smooth_sampler, at / size, layer, 0.0).r;
            }
            if (in.kind & 64u) != 0u {
                cover = text_weight(cover, color.rgb);
            }
            paint.fill = cover;
        }
        case COLOR: {
            let at = atlas_point(in.kind, q, in.a, in.b);
            let size = vec2<f32>(textureDimensions(colors));
            let layer = i32(in.kind >> 8u);
            let texel = textureSampleLevel(colors, smooth_sampler, at / size, layer, 0.0);
            return texel * color.a * clip;
        }
        case IMAGE: {
            let f = (q - in.a.xy) / (in.a.zw - in.a.xy);
            // Which of the smaller copies suits this size.
            let width = f32(textureDimensions(picture).x) * in.b.z;
            let level = max(log2(width / (in.a.z - in.a.x)), 0.0);
            let texel = textureSampleLevel(picture, smooth_sampler, in.b.xy + f * in.b.zw, level);
            let edge = slab(q.x, in.a.x, in.a.z) * slab(q.y, in.a.y, in.a.w);
            return texel * color.a * edge * clip;
        }
        default: {
            paint.fill = in.cover;
        }
    }
    // The outline goes over the fill.
    let under = color.a * paint.fill;
    let over = second.a * paint.stroke;
    let rgb = second.rgb * over + color.rgb * under * (1.0 - over);
    return vec4<f32>(rgb, over + under * (1.0 - over)) * clip;
}
