// Steering the selected arrow: the dots on it, and the points that they stand for.
import { space, view } from './camera';
import { drawn, viaOf } from './geometry';
import type { Box, Edge } from './model';
import type { Pt } from './routes';
import { change, store } from './store';

/** A dot on an arrow. A solid one is a point the line has to pass. A hollow one is a good place to pull. */
export interface Dot {
  at: Pt;
  /** Which of the arrow's points it is, or where in the list a new one goes. */
  i: number;
  solid: boolean;
}

const tidyNumber = (v: number) => +v.toFixed(3);
/** A place on screen, in the units that the arrow's points are in. */
export function toUnits(e: Edge, [x, y]: Pt): Pt {
  const s = space(store.D.shared(...store.D.ends(e)));
  return [tidyNumber((x - s.x) / s.k), tidyNumber((y - s.y) / s.k)];
}

/** The nearest place on a path, no earlier than a distance along it. */
function nearest(pts: Pt[], [x, y]: Pt, after = 0) {
  let best = { at: pts[0], along: after, off: Infinity },
    sum = 0;
  for (let i = 1; i < pts.length; i++) {
    const [ax, ay] = pts[i - 1],
      dx = pts[i][0] - ax,
      dy = pts[i][1] - ay,
      len = Math.hypot(dx, dy);
    if (len && sum + len >= after) {
      const t = Math.min(1, Math.max(((x - ax) * dx + (y - ay) * dy) / (len * len), (after - sum) / len, 0)),
        at: Pt = [ax + t * dx, ay + t * dy],
        off = Math.hypot(at[0] - x, at[1] - y);
      if (off < best.off - 0.01) best = { at, along: sum + t * len, off };
    }
    sum += len;
  }
  return best;
}

/** Every dot of an arrow, as it was last drawn. */
export function dots(e: Edge): Dot[] {
  const path = drawn(e);
  if (!path) return [];
  const { pts, spot } = path,
    via = viaOf(e),
    out: Dot[] = [];
  let along = 0;
  const places = via.map((v, i) => {
    const n = nearest(pts, v, along);
    along = n.along;
    // Lines side by side are drawn a little beside their points, and the dot belongs on the line.
    out.push({ at: n.off < 40 ? n.at : v, i, solid: true });
    return n.along;
  });
  let sum = 0;
  for (let i = 1; i < pts.length; i++) {
    const [p, q] = [pts[i - 1], pts[i]],
      flat = Math.abs(p[0] - q[0]) > Math.abs(p[1] - q[1]) ? 0 : 1,
      end = flat ? view.H : view.W;
    let a = Math.max(Math.min(p[flat], q[flat]), 0),
      b = Math.min(Math.max(p[flat], q[flat]), end);
    if (
      spot &&
      p[1 - flat] > [spot.y, spot.x][flat] - 12 &&
      p[1 - flat] < [spot.y + spot.h, spot.x + spot.w][flat] + 12
    ) {
      // Beside the label, on the side with more room.
      const [from, to] = flat ? [spot.y, spot.y + spot.h] : [spot.x, spot.x + spot.w];
      if (from < b && to > a) {
        if (from - a > b - to) b = from;
        else a = to;
      }
    }
    const m = (a + b) / 2,
      at: Pt = flat ? [p[0], m] : [m, p[1]],
      here = sum + Math.abs(m - p[flat]);
    if (b - a > 36 && out.every((d) => Math.hypot(d.at[0] - at[0], d.at[1] - at[1]) > 26))
      out.push({ at, i: places.filter((v) => v < here).length, solid: false });
    sum += Math.hypot(p[0] - q[0], p[1] - q[1]);
  }
  return out;
}

/** What a press on the selected arrow takes hold of: one of its dots, or the line itself. */
export function grab(x: number, y: number, near: number): Dot | null {
  const e = store.edge;
  if (!e) return null;
  const far = (d: Dot) => Math.hypot(d.at[0] - x, d.at[1] - y),
    hits = dots(e)
      .filter((d) => far(d) < near)
      .sort((a, b) => +b.solid - +a.solid || far(a) - far(b));
  if (hits[0]) return hits[0];
  const path = drawn(e),
    on = path && nearest(path.pts, [x, y]);
  if (!on || on.off > 7) return null;
  let along = 0;
  const i = viaOf(e).filter((v) => (along = nearest(path.pts, v, along).along) < on.along).length;
  return { at: on.at, i, solid: false };
}

/** Lines a dragged point up with the points or boxes before and after it, so that the line stays straight there. */
export function straighten(e: Edge, i: number, [x, y]: Pt): { at: Pt; guides: [number, number, number, number][] } {
  const pts = drawn(e)?.pts ?? [],
    via = viaOf(e),
    guides: [number, number, number, number][] = [];
  let bx = 6,
    by = 6,
    at: Pt = [x, y];
  for (const p of [via[i - 1] ?? pts[0], via[i + 1] ?? pts.at(-1)]) {
    if (!p) continue;
    if (Math.abs(p[0] - x) < bx) {
      bx = Math.abs(p[0] - x);
      at = [p[0], at[1]];
      guides[0] = [p[0], p[1], p[0], y];
    }
    if (Math.abs(p[1] - y) < by) {
      by = Math.abs(p[1] - y);
      at = [at[0], p[1]];
      guides[1] = [p[0], p[1], x, p[1]];
    }
  }
  return { at, guides: guides.filter(Boolean) };
}

export const setVia = (e: Edge, via: Pt[] | undefined) =>
  change([{ t: 'eset', id: e.id, v: { via: via?.length ? via : undefined } }]);
export const removeDot = (e: Edge, i: number) => setVia(e, e.via?.toSpliced(i, 1));

/** Arrows whose points should come along when these boxes move together: both ends are in the boxes, the points are not. */
export function carried(ns: Box[]) {
  const { D } = store,
    holds = (end: Box) => ns.some((n) => D.inside(end, n));
  return D.edges.flatMap((e) => {
    if (!e.via) return [];
    const ends = D.ends(e),
      top = D.shared(...ends);
    return ends.every(holds) && !holds(top) ? [{ e, via: e.via, k: space(top).k }] : [];
  });
}
/** Points moved by a distance on screen. */
export const shifted = (via: Pt[], dx: number, dy: number, k: number): Pt[] =>
  via.map(([x, y]) => [x + dx / k, y + dy / k]);
