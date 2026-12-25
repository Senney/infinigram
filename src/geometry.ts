// Where things are on screen, and what is under the pointer.
import { forget, space, view } from './camera';
import { isLeaf, isRow } from './library';
import { UNIT, interiorH, type Box, type Edge } from './model';
import type { Anchor, Pt, Rect } from './routes';
import { isRoot, store, up } from './store';
import { clamp, lerp, smooth } from './util';

export function rect(n: Box): Rect {
  const s = space(n);
  return { x: s.x, y: s.y, w: UNIT * s.k, h: interiorH(n) * s.k };
}

/** 0 when a box is closed, 1 when its contents are fully shown. */
export function openAt(n: Box, r: Rect): number {
  if (isRoot(n)) return 1;
  if (isLeaf(n.kind)) return 0;
  if (n.kind === 'table') return smooth((r.w - 130) / 50); // an ERD is about its columns, so tables open early
  if (n.kind === 'class') return smooth((r.w - 165) / 45);
  const m = isRow(n.kind) ? r.h * 2.1 : Math.min(r.w, r.h * 1.5);
  return n.kind === 'group' ? smooth((m - 70) / 50) : smooth((m - 250) / 170);
}
export const openness = (n: Box) => openAt(n, rect(n));
export const over = (r: Rect, x: number, y: number) => x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h;
export const covers = (r: Rect) => r.x <= 0 && r.y <= 0 && r.x + r.w >= view.W && r.y + r.h >= view.H;

const round = (n: Box) => !!n.shape && n.shape !== 'cylinder';
/** An arrow end glides from a closed box to the part inside it as the box opens. */
export function anchor(n: Box, top: Box): Anchor {
  const p = store.D.path(n);
  let i = p.indexOf(top) + 1,
    r: Anchor = rect(p[i]),
    mid = round(p[i]);
  for (; i < p.length - 1; i++) {
    const o = openAt(p[i], rect(p[i]));
    if (!o) break;
    const q = rect(p[i + 1]);
    r = { x: lerp(r.x, q.x, o), y: lerp(r.y, q.y, o), w: lerp(r.w, q.w, o), h: lerp(r.h, q.h, o) };
    if (o === 1) mid = round(p[i + 1]);
  }
  r.flat = isRow(n.kind);
  r.mid = mid && openAt(p[i], rect(p[i])) < 1;
  if (r.mid) r.shape = p[i].shape;
  return r;
}

export function boundsOf(ns: Box[]): Rect {
  let x0 = Infinity,
    y0 = Infinity,
    x1 = -Infinity,
    y1 = -Infinity;
  for (const n of ns) {
    const r = rect(n);
    x0 = Math.min(x0, r.x);
    y0 = Math.min(y0, r.y);
    x1 = Math.max(x1, r.x + r.w);
    y1 = Math.max(y1, r.y + r.h);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

/** The deepest box that fills most of the window: "where you are". */
export function here(): Box {
  let n = view.cam.f;
  for (;;) {
    const q = n.kids.find((k) => {
      if (isLeaf(k.kind)) return false;
      const r = rect(k);
      return (
        over(r, (view.W + view.inset) / 2, view.H / 2) &&
        (r.w > (view.W - view.inset) * 0.55 || r.h > view.H * 0.6) &&
        openAt(k, r) > 0.5
      );
    });
    if (!q) return n;
    n = q;
  }
}

function toSegment(x: number, y: number, [ax, ay]: Pt, [bx, by]: Pt) {
  const dx = bx - ax,
    dy = by - ay,
    t = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1), 0, 1);
  return Math.hypot(x - ax - t * dx, y - ay - t * dy);
}
function nearInk(n: Box, r: Rect, x: number, y: number) {
  const p = n.pts!,
    s = r.w / UNIT,
    near = Math.max(8, (n.sw! * r.w) / n.w / 2 + 4);
  const at = (i: number): Pt => [r.x + p[i] * s, r.y + p[i + 1] * s];
  for (let i = 2; i < p.length; i += 2) if (toSegment(x, y, at(i - 2), at(i)) < near) return true;
  return false;
}
/** The deepest visible box under a point. */
export function hit(x: number, y: number, skip?: (k: Box) => boolean): Box {
  let n = view.cam.f;
  while (up(n) && !over(rect(n), x, y)) n = up(n)!;
  for (;;) {
    if (openness(n) < 0.5) return n;
    const q = n.kids.findLast((k) => {
      if (skip?.(k)) return false;
      const r = rect(k);
      return k.kind === 'ink' ? nearInk(k, r, x, y) : r.w > 6 && over(r, x, y);
    });
    if (!q) return n;
    n = q;
  }
}
/** The open box under a point: where something dropped there would go. */
export function room(x: number, y: number, skip?: (k: Box) => boolean): Box {
  const n = hit(x, y, (k) => isLeaf(k.kind) || !!skip?.(k));
  return openness(n) < 0.5 && up(n) ? up(n)! : n;
}
export const movable = (n: Box) => !!up(n) && !covers(rect(n));

/** Arrow pieces on screen, filled in while drawing. */
export const edgeHits: [Edge, Pt, Pt][] = [];
/** The arrow nearest to a point, if one is close enough to mean. */
export function hitEdge(x: number, y: number): Edge | undefined {
  let best: Edge | undefined,
    near = 7;
  for (const [e, p, q] of edgeHits) {
    const d = toSegment(x, y, p, q);
    if (d < 7 && d <= near) {
      best = e;
      near = d;
    }
  }
  return best;
}
export const canLink = (a?: Box | null, b?: Box | null) =>
  !!a && !!b && a !== b && !!up(a) && !!up(b) && !store.D.inside(a, b) && !store.D.inside(b, a);

/** The four places beside a selected box where an arrow can be pulled out. */
export function handles(n: Box): Pt[] {
  const r = rect(n),
    g = 16;
  return [
    [r.x + r.w + g, r.y + r.h / 2],
    [r.x + r.w / 2, r.y + r.h + g],
    [r.x - g, r.y + r.h / 2],
    [r.x + r.w / 2, r.y - g],
  ];
}
export const showsHandles = (n: Box) => {
  const r = rect(n);
  return !isLeaf(n.kind) && movable(n) && r.w > 50 && r.h > 24;
};
export { forget };
