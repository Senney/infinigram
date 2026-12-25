// Where the boxes of a diagram are when it is looked at from somewhere. Nothing here knows about the screen or about
// what is open in the app, so it works for a picture of another diagram, and in a test, just the same.
import { isLeaf, isRow, kindOf } from './kinds';
import { UNIT, interiorH, type Box, type Diagram, type Edge } from './model';
import type { Anchor, Pt, Rect } from './routes';
import { shapeOf } from './shapes';
import { clamp, lerp, smooth } from './util';

/** The middle of the view, held in the units of one box (f), and pixels per unit there (k). */
export interface Camera {
  f: Box;
  x: number;
  y: number;
  k: number;
}
/** The window or picture to fill. */
export interface Frame {
  W: number;
  H: number;
  /** Space taken on the left. */
  inset: number;
  /** Space taken at the bottom. */
  foot: number;
}
export interface Space {
  x: number;
  y: number;
  k: number;
}

export class Where {
  private memo = new Map<Box, Space>();
  constructor(
    readonly D: Diagram,
    readonly cam: Camera,
    readonly W: number,
    readonly H: number,
  ) {}

  /** Where the inside of n starts on screen, and pixels per unit there. */
  space(n: Box): Space {
    const { D, cam, memo } = this;
    let r = memo.get(n);
    if (r) return r;
    let c = cam.f,
      s = memo.get(c);
    if (!s) memo.set(c, (s = { x: this.W / 2 - cam.x * cam.k, y: this.H / 2 - cam.y * cam.k, k: cam.k }));
    if (n === c) return s;
    if (!memo.has(D.root))
      for (let p = D.up(c); p; c = p, p = D.up(c)) {
        const k: number = s.k / (c.w / UNIT);
        memo.set(p, (s = { k, x: s.x - c.x * k, y: s.y - c.y * k }));
      }
    r = memo.get(n);
    if (r) return r;
    const p = this.space(D.up(n)!);
    memo.set(n, (r = { x: p.x + n.x * p.k, y: p.y + n.y * p.k, k: (p.k * n.w) / UNIT }));
    return r;
  }

  rect(n: Box): Rect {
    const s = this.space(n);
    return { x: s.x, y: s.y, w: UNIT * s.k, h: interiorH(n) * s.k };
  }

  /** 0 when a box is closed, 1 when its contents are fully shown. */
  openness(n: Box, r = this.rect(n)): number {
    if (n === this.D.root) return 1;
    const { leaf, row, opens = { from: 250, over: 170 } } = kindOf(n.kind);
    if (leaf) return 0;
    const size = opens.by === 'width' ? r.w : row ? r.h * 2.1 : Math.min(r.w, r.h * 1.5);
    return smooth((size - opens.from) / opens.over);
  }

  covers(r: Rect) {
    return r.x <= 0 && r.y <= 0 && r.x + r.w >= this.W && r.y + r.h >= this.H;
  }

  /** An arrow end glides from a closed box to the part inside it as the box opens. */
  anchor(n: Box, top: Box): Anchor {
    const p = this.D.path(n);
    let i = p.indexOf(top) + 1,
      r: Anchor = this.rect(p[i]),
      mid = !!shapeOf(p[i]).mid;
    for (; i < p.length - 1; i++) {
      const o = this.openness(p[i]);
      if (!o) break;
      const q = this.rect(p[i + 1]);
      r = { x: lerp(r.x, q.x, o), y: lerp(r.y, q.y, o), w: lerp(r.w, q.w, o), h: lerp(r.h, q.h, o) };
      if (o === 1) mid = !!shapeOf(p[i + 1]).mid;
    }
    r.flat = isRow(n.kind);
    r.mid = mid && this.openness(p[i]) < 1;
    if (r.mid) r.shape = p[i].shape;
    return r;
  }

  /** The points that an arrow has to pass, on screen. */
  via(e: Edge, top = this.D.shared(...this.D.ends(e))): Pt[] {
    const s = this.space(top);
    return (e.via ?? []).map(([x, y]) => [s.x + x * s.k, s.y + y * s.k]);
  }
}

// ---------- cameras ----------
export function outOf(D: Diagram, c: Camera): Camera {
  const n = c.f,
    s = n.w / UNIT;
  return { f: D.up(n)!, x: n.x + c.x * s, y: n.y + c.y * s, k: c.k / s };
}
function into(c: Camera, n: Box): Camera {
  const s = n.w / UNIT;
  return { f: n, x: (c.x - n.x) / s, y: (c.y - n.y) / s, k: c.k * s };
}

/** The same view, held in the units of the deepest box that fills it. So the numbers stay small and zoom has no numeric
 *  floor. It also stops people from getting lost outside the diagram. */
export function settle(D: Diagram, c: Camera, W: number, H: number): Camera {
  for (;;) {
    const hw = W / 2 / c.k,
      hh = H / 2 / c.k;
    if (D.up(c.f) && (c.x - hw < 0 || c.y - hh < 0 || c.x + hw > UNIT || c.y + hh > interiorH(c.f))) c = outOf(D, c);
    else break;
  }
  for (;;) {
    const hw = W / 2 / c.k,
      hh = H / 2 / c.k;
    const n = c.f.kids.find(
      (q) => !isLeaf(q.kind) && c.x - hw >= q.x && c.y - hh >= q.y && c.x + hw <= q.x + q.w && c.y + hh <= q.y + q.h,
    );
    if (!n) break;
    c = into(c, n);
  }
  if (c.f === D.root) {
    const b = extentOf(D, c.f);
    c = {
      ...c,
      k: Math.max(c.k, Math.min(W / b.w, H / b.h) * 0.3),
      x: clamp(c.x, b.x - b.w * 0.6, b.x + b.w * 1.6),
      y: clamp(c.y, b.y - b.h * 0.6, b.y + b.h * 1.6),
    };
  }
  return c;
}

// The outermost canvas has no walls: its extent is wherever its boxes are.
const extents = new WeakMap<Diagram, { rev: number; is: Rect }>();
export function extentOf(D: Diagram, n: Box): Rect {
  if (n !== D.root) return { x: 0, y: 0, w: UNIT, h: interiorH(n) };
  const known = extents.get(D);
  if (known?.rev === D.rev) return known.is;
  let x0 = 0,
    y0 = 0,
    x1 = UNIT,
    y1 = interiorH(n);
  for (const k of n.kids) {
    x0 = Math.min(x0, k.x - 40);
    y0 = Math.min(y0, k.y - 40);
    x1 = Math.max(x1, k.x + k.w + 40);
    y1 = Math.max(y1, k.y + k.h + 40);
  }
  const is = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
  extents.set(D, { rev: D.rev, is });
  return is;
}

/** The camera that fits a box in a window. */
export function fit(D: Diagram, n: Box, { W, H, inset, foot }: Frame): Camera {
  if (isLeaf(n.kind)) n = D.up(n)!;
  const top = 64,
    bottom = 76 + foot,
    b = extentOf(D, n),
    m = n === D.root ? 0.98 : 0.93;
  // A very small window has no room left over, and a zoom of zero or less could never recover.
  const k = Math.min((Math.max(40, W - inset) * m) / b.w, (Math.max(40, H - top - bottom) * m) / b.h);
  return { f: n, x: b.x + b.w / 2 - inset / 2 / k, y: b.y + b.h / 2 - (top - bottom) / 2 / k, k };
}
