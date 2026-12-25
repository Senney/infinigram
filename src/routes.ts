// Works out the path of an arrow between two boxes: level and upright pieces only, around other boxes where it can.
import type { Shape } from './model';

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Anchor extends Rect {
  /** Round and pointed shapes are only met at the middle of a side. */
  mid?: boolean;
  /** The outline of such a shape. */
  shape?: Shape;
  /** Rows of a table or class are only met at the left or right, so the arrow does not cross other rows. */
  flat?: boolean;
}
export type Pt = [number, number];

/** The path if nothing were in the way. Null when the boxes overlap. */
export function direct(A: Anchor, B: Anchor): Pt[] | null {
  const y0 = Math.max(A.y, B.y),
    y1 = Math.min(A.y + A.h, B.y + B.h);
  const x0 = Math.max(A.x, B.x),
    x1 = Math.min(A.x + A.w, B.x + B.w);
  const ax = A.x + A.w / 2,
    ay = A.y + A.h / 2,
    bx = B.x + B.w / 2,
    by = B.y + B.h / 2;
  const right = B.x >= A.x + A.w,
    left = A.x >= B.x + B.w,
    below = B.y >= A.y + A.h,
    above = A.y >= B.y + B.h;
  // Where one straight line can meet both boxes.
  const line = (lo: number, hi: number, am: number, bm: number, min: number) => {
    if (hi - lo <= min) return null;
    if (A.mid) return am > lo && am < hi && (!B.mid || Math.abs(am - bm) < 3) ? am : null;
    if (B.mid) return bm > lo && bm < hi ? bm : null;
    return (lo + hi) / 2;
  };
  if (right || left) {
    const p = right ? A.x + A.w : A.x,
      q = right ? B.x : B.x + B.w;
    const y = line(y0, y1, ay, by, Math.min(A.h, B.h) * 0.25);
    if (y !== null)
      return [
        [p, y],
        [q, y],
      ];
    if (!((below || above) && Math.abs(q - p) < Math.min(A.w, B.w) * 0.15)) {
      const m = (p + q) / 2;
      return [
        [p, ay],
        [m, ay],
        [m, by],
        [q, by],
      ];
    }
  }
  if (below || above) {
    const p = below ? A.y + A.h : A.y,
      q = below ? B.y : B.y + B.h;
    const x = line(x0, x1, ax, bx, Math.min(A.w, B.w) * 0.25);
    if (x !== null)
      return [
        [x, p],
        [x, q],
      ];
    const m = (p + q) / 2;
    return [
      [ax, p],
      [ax, m],
      [bx, m],
      [bx, q],
    ];
  }
  return null;
}

/** How many of the boxes a path runs through. */
export function crossings(pts: Pt[], boxes: Rect[]): number {
  let n = 0;
  for (const r of boxes) {
    const ix = r.w * 0.02,
      iy = r.h * 0.02;
    for (let i = 1; i < pts.length; i++) {
      const [ax, ay] = pts[i - 1],
        [bx, by] = pts[i];
      if (
        Math.max(ax, bx) > r.x + ix &&
        Math.min(ax, bx) < r.x + r.w - ix &&
        Math.max(ay, by) > r.y + iy &&
        Math.min(ay, by) < r.y + r.h - iy
      ) {
        n++;
        break;
      }
    }
  }
  return n;
}

/** Every simple path that turns in a gap beside one of the boxes: Z and U shapes, and single corners. */
function detours(A: Anchor, B: Anchor, boxes: Rect[], gap: number): Pt[][] {
  const out: Pt[][] = [];
  const ax = A.x + A.w / 2,
    ay = A.y + A.h / 2,
    bx = B.x + B.w / 2,
    by = B.y + B.h / 2;
  const sideX = (R: Rect, x: number) => (x >= R.x + R.w + gap / 2 ? R.x + R.w : x <= R.x - gap / 2 ? R.x : null);
  const sideY = (R: Rect, y: number) => (y >= R.y + R.h + gap / 2 ? R.y + R.h : y <= R.y - gap / 2 ? R.y : null);
  for (const r of [...boxes, A, B]) {
    for (const x of [r.x - gap, r.x + r.w + gap]) {
      const p = sideX(A, x),
        q = sideX(B, x);
      if (p !== null && q !== null)
        out.push([
          [p, ay],
          [x, ay],
          [x, by],
          [q, by],
        ]);
    }
    for (const y of [r.y - gap, r.y + r.h + gap]) {
      const p = sideY(A, y),
        q = sideY(B, y);
      if (p !== null && q !== null)
        out.push([
          [ax, p],
          [ax, y],
          [bx, y],
          [bx, q],
        ]);
    }
  }
  const px = sideX(A, bx),
    qy = sideY(B, ay),
    py = sideY(A, by),
    qx = sideX(B, ax);
  if (px !== null && qy !== null)
    out.push([
      [px, ay],
      [bx, ay],
      [bx, qy],
    ]);
  if (py !== null && qx !== null)
    out.push([
      [ax, py],
      [ax, by],
      [qx, by],
    ]);
  return out;
}

const length = (pts: Pt[]) =>
  pts.reduce((s, p, i) => (i ? s + Math.abs(p[0] - pts[i - 1][0]) + Math.abs(p[1] - pts[i - 1][1]) : 0), 0);

/** Leaves both boxes sideways: straight across, a Z between them, or a C around one side. */
function sideways(A: Anchor, B: Anchor, boxes: Rect[], gap: number): Pt[] | null {
  const ay = A.y + A.h / 2,
    by = B.y + B.h / 2,
    tries: Pt[][] = [];
  const add = (x: number) => {
    const end = (R: Rect) => (x >= R.x + R.w ? R.x + R.w : x <= R.x ? R.x : null),
      p = end(A),
      q = end(B);
    if (p === null || q === null) return;
    if (Math.abs(ay - by) < 1 && p !== q)
      tries.push([
        [p, ay],
        [q, ay],
      ]);
    else
      tries.push([
        [p, ay],
        [x, ay],
        [x, by],
        [q, by],
      ]);
  };
  add(A.x + A.w <= B.x ? (A.x + A.w + B.x) / 2 : (B.x + B.w + A.x) / 2);
  add(Math.max(A.x + A.w, B.x + B.w) + gap);
  add(Math.min(A.x, B.x) - gap);
  for (const r of boxes) {
    add(r.x - gap);
    add(r.x + r.w + gap);
  }
  return pick(tries, boxes);
}
/** The path through the fewest boxes, and of those the shortest. Earlier ones win ties. */
function pick(tries: Pt[][], boxes: Rect[], others: Pt[][] = [], cost = 0): Pt[] | null {
  let best: Pt[] | null = null,
    score = Infinity;
  for (const pts of tries) {
    const s = crossings(pts, boxes) * 1e9 + length(pts) + others.reduce((n, o) => n + meets(pts, o), 0) * cost;
    if (s < score - 0.5) {
      best = pts;
      score = s;
    }
  }
  return best;
}

/** How many times two paths cross or run along each other. */
function meets(a: Pt[], b: Pt[]): number {
  let n = 0;
  for (let i = 1; i < a.length; i++)
    for (let j = 1; j < b.length; j++) {
      const p = a[i - 1],
        q = a[i],
        r = b[j - 1],
        s = b[j];
      if (
        Math.max(p[0], q[0]) >= Math.min(r[0], s[0]) &&
        Math.max(r[0], s[0]) >= Math.min(p[0], q[0]) &&
        Math.max(p[1], q[1]) >= Math.min(r[1], s[1]) &&
        Math.max(r[1], s[1]) >= Math.min(p[1], q[1])
      )
        n++;
    }
  return n;
}

/** others gives the plain paths of the arrows nearby. It is only called when an arrow has to go around something. */
export function route(A: Anchor, B: Anchor, boxes: Rect[] = [], gap = 12, others?: () => Pt[][]): Pt[] | null {
  if (A.flat || B.flat) return sideways(A, B, boxes, gap * 1.6);
  const plain = direct(A, B);
  if (!plain || !crossings(plain, boxes)) return plain;
  return pick([plain, ...detours(A, B, boxes, gap)], boxes, others?.(), gap * 12);
}
