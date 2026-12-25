// Works out what to draw for a diagram seen from somewhere: which boxes, how far open, the path of every arrow and the
// place of every label. It draws nothing and needs no browser, only a way to measure text. paint.ts draws the result, and
// clicks, steering and pictures read the same one.
import { isSolid } from './kinds';
import { separate, type Strand } from './lanes';
import { wayOf, type Way } from './links';
import type { Box, Diagram, Edge } from './model';
import type { Mark } from './propose';
import { route, type Anchor, type Pt, type Rect } from './routes';
import { steer } from './steer';
import { clamp } from './util';
import { Where, type Camera } from './where';

/** All that decides what a picture looks like. */
export interface Scene {
  D: Diagram;
  cam: Camera;
  W: number;
  H: number;
  /** Space on the left that labels stay out of. */
  inset: number;
  /** What is selected. */
  boxes: readonly Box[];
  edge: Edge | null;
  /** Suggested changes to point out, by box or arrow id. */
  marks: ReadonlyMap<string, Mark> | null;
}
/** The width of a label at a size in pixels. */
export type Measure = (text: string, px: number) => number;

export interface Arrow {
  e: Edge;
  pts: Pt[];
  /** How big its line and ends are. 1 is full size. */
  size: number;
  /** How it runs for the selected boxes, if it touches them. */
  way: Way | null;
  /** It stands out: it is selected, or touches a selected box. */
  on: boolean;
  note?: Mark;
  /** It belongs to a box further out, and only shows inside this one. */
  clipped: boolean;
}
export interface Spot extends Rect {
  /** Reads from bottom to top. */
  up: boolean;
  /** The part of the line to blank out behind the text, if any. */
  back: Rect | null;
}
export interface Label {
  arrow: Arrow;
  px: number;
  spot: Spot;
}
/** A box on screen, with what to draw in it. */
export interface Seen {
  n: Box;
  r: Rect;
  alpha: number;
  /** 0 when it is closed, 1 when its contents are fully shown. */
  open: number;
  note?: Mark;
  /** How strong what is inside shows. Without it, there is nothing to see of the inside. */
  inner: number;
  arrows: Arrow[];
  labels: Label[];
  kids: Seen[];
}
export interface Path {
  pts: Pt[];
  /** Where its label is. */
  spot?: Rect;
}
export interface Layout {
  scene: Scene;
  where: Where;
  /** The box that fills the picture, with all else in it. */
  top: Seen;
  /** How many boxes there are to draw. */
  shown: number;
  /** The path of each arrow that was needed, or null where it has none. */
  paths: ReadonlyMap<Edge, Path | null>;
  /** The arrow pieces that a click can find. */
  hits: readonly [Edge, Pt, Pt][];
}

/** How far apart arrows that share a way are drawn. It grows as you zoom in, up to room for a label on each. */
const LANE = 24;
const touch = (a: Rect, b: Rect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

// ---------- paths ----------
interface Found extends Path {
  top: Box;
  wide: number;
}
/** Finds the paths of arrows, one level at a time, and remembers them. */
class Paths {
  readonly found = new Map<Edge, Found | null>();
  private walls = new Map<Box, [Box, Rect][]>();
  private plain = new Map<Box, [Edge, Pt[]][]>();
  constructor(private at: Where) {}

  of(e: Edge): Found | null {
    const { D } = this.at;
    if (!this.found.has(e)) this.find(D.shared(...D.ends(e)));
    return this.found.get(e) ?? null;
  }

  /** Boxes an arrow should go around: the solid ones beside the two it joins. */
  private obstacles(top: Box, a: Box, b: Box): Rect[] {
    let list = this.walls.get(top);
    if (!list) {
      const solid = top.kids.filter((k) => isSolid(k.kind));
      this.walls.set(top, (list = solid.length > 60 ? [] : solid.map((k) => [k, this.at.rect(k)])));
    }
    const { D } = this.at;
    return list.filter(([k]) => !D.inside(a, k) && !D.inside(b, k)).map(([, r]) => r);
  }

  /** The plain paths of the arrows on a level, for detours to keep clear of. */
  private neighbours(top: Box): [Edge, Pt[]][] {
    const { at } = this,
      { D } = at;
    let list = this.plain.get(top);
    if (!list) {
      list = [];
      const all = D.edgesIn(top);
      if (all.length <= 80)
        for (const e of all) {
          const [a, b] = D.ends(e),
            A = D.shared(a, b) === top && at.anchor(a, top),
            B = A && at.anchor(b, top),
            p = A && B && (this.steered(e, top, A, B, []) ?? route(A, B));
          if (p) list.push([e, p]);
        }
      this.plain.set(top, list);
    }
    return list;
  }

  /** The path of an arrow that was given points to pass, or null for one that finds its own way. */
  private steered(e: Edge, top: Box, A: Anchor, B: Anchor, boxes: Rect[]) {
    const { at } = this;
    return e.via ? steer(A, B, at.via(e, top), boxes, at.rect(top).w * 0.026) : null;
  }

  /** The paths of all the arrows on a level. They are worked out together, so that none hides another. */
  private find(top: Box) {
    const { at } = this,
      { D, W, H } = at,
      wide = at.rect(top).w,
      M = 4000,
      edges: Edge[] = [],
      strands: Strand[] = [];
    for (const e of D.edgesIn(top)) {
      const [a, b] = D.ends(e);
      if (D.shared(a, b) !== top) continue;
      const A = at.anchor(a, top),
        B = at.anchor(b, top),
        around = this.obstacles(top, a, b),
        own = this.steered(e, top, A, B, around),
        pts =
          own ??
          route(A, B, around, wide * 0.026, () =>
            this.neighbours(top)
              .filter(([o]) => o !== e)
              .map(([, p]) => p),
          );
      if (pts) {
        edges.push(e);
        strands.push({ pts, a: A, b: B, ...(own ? { via: at.via(e, top) } : {}) });
      } else this.found.set(e, null);
    }
    const apart = separate(
      strands,
      (this.walls.get(top) ?? []).map(([, r]) => r),
      Math.min(wide * 0.011, LANE),
      wide * 1e-5,
    );
    edges.forEach((e, i) =>
      this.found.set(e, {
        // Every piece is level or upright, so far-off ends can be pulled in safely.
        pts: apart[i].map(([x, y]): Pt => [clamp(x, -M, W + M), clamp(y, -M, H + M)]),
        top,
        wide,
      }),
    );
  }
}

// ---------- the whole picture ----------
export function layout(scene: Scene, measure: Measure): Layout {
  const { D, W, H, marks } = scene,
    at = new Where(D, scene.cam, W, H),
    paths = new Paths(at),
    chosen = new Set(scene.boxes),
    /** All arrow pieces so far, and the places taken by labels. */
    pieces: [Edge, Pt, Pt][] = [],
    taken: Rect[] = [],
    hits: [Edge, Pt, Pt][] = [];
  let shown = 0;

  /** What to point out about a box. Something new is marked once, not again on everything in it. */
  function noteOn(n: Box): Mark | undefined {
    const m = marks?.get(n.id),
      p = D.up(n);
    return !p || (m === 'add' && marks!.get(p.id) === 'add') ? undefined : m;
  }
  function noteOnEdge(e: Edge): Mark | undefined {
    const m = marks?.get(e.id);
    if (m !== 'add') return m;
    const inside = D.path(D.shared(...D.ends(e)));
    return inside.some((n) => marks!.get(n.id) === 'add') ? undefined : m;
  }

  function see(n: Box, alpha: number): Seen | null {
    const r = at.rect(n),
      root = n === D.root;
    // The outermost canvas has no walls, so its own rectangle says nothing about where its boxes are.
    if (!root && (r.x > W || r.y > H || r.x + r.w < 0 || r.y + r.h < 0 || (r.w < 2 && r.h < 2))) return null;
    shown++;
    const note = noteOn(n);
    if (note === 'delete') alpha *= 0.4;
    const open = at.openness(n, r),
      inner = open > 0.5 ? alpha * (2 * open - 1) : 0,
      seen: Seen = { n, r, alpha, open, note, inner, arrows: [], labels: [], kids: [] };
    if (open <= 0.5) return seen;
    arrowsIn(seen, root ? null : r);
    for (const q of n.kids) {
      const kid = see(q, inner);
      if (kid) seen.kids.push(kid);
    }
    return seen;
  }

  /** The arrows in a box, and then their labels, so that no arrow runs through the text of another. */
  function arrowsIn(box: Seen, clip: Rect | null) {
    const { n, r, inner } = box;
    if (inner < 0.02) return;
    const waiting: { arrow: Arrow; R: Found; seen: [Pt, Pt][]; must: boolean }[] = [];
    for (const e of D.edgesIn(n)) {
      const R = paths.of(e);
      if (!R) continue;
      const { pts, top } = R,
        xs = pts.map((p) => p[0]),
        ys = pts.map((p) => p[1]);
      if (Math.max(...xs) < 0 || Math.min(...xs) > W || Math.max(...ys) < 0 || Math.min(...ys) > H) continue;
      const way = wayOf(D, e, chosen),
        arrow: Arrow = {
          e,
          pts,
          size: clamp((n === top ? r.w : R.wide) / 900, 0.25, 1),
          way,
          on: scene.edge === e || !!way,
          note: noteOnEdge(e),
          clipped: n !== top && !!clip,
        };
      box.arrows.push(arrow);
      const seen: [Pt, Pt][] = [];
      for (let i = 1; i < pts.length; i++) {
        const p = pts[i - 1],
          q = pts[i];
        if (
          Math.max(p[0], q[0]) < 0 ||
          Math.min(p[0], q[0]) > W ||
          Math.max(p[1], q[1]) < 0 ||
          Math.min(p[1], q[1]) > H
        )
          continue;
        if (n === top || !R.spot) hits.push([e, p, q]);
        pieces.push([e, p, q]);
        seen.push([p, q]);
      }
      if (e.label && seen.length && !R.spot) {
        // Labels of arrows that join something deeper inside the selection still wait for room.
        const must = scene.edge === e || scene.boxes.some((q) => q.id === e.from || q.id === e.to);
        waiting.push({ arrow, R, seen, must });
      }
    }
    if (!waiting.length) return;
    const near = n.kids
      .filter((k) => isSolid(k.kind))
      .map((k) => at.rect(k))
      .filter((b) => b.x < W && b.y < H && b.x + b.w > 0 && b.y + b.h > 0);
    // What is selected gets the first pick.
    for (const { arrow, R, seen, must } of waiting.sort((a, b) => +b.must - +a.must || +b.arrow.on - +a.arrow.on)) {
      const px = clamp(R.wide * 0.0135, 0, 14),
        { e, clipped } = arrow;
      if (px <= 6) continue;
      const spot = place(e, seen, measure(e.label!, px) + px * 0.9, px, near, clipped ? clip : null, must);
      if (!spot) continue;
      R.spot = spot;
      taken.push(spot);
      box.labels.push({ arrow, px, spot });
    }
  }

  /** Finds a clear place for a label on its own arrow, on the longest piece that has one. Without one the label waits
   *  until you zoom in further, unless it must be shown. */
  function place(
    e: Edge,
    seen: [Pt, Pt][],
    w: number,
    px: number,
    boxes: Rect[],
    clip: Rect | null,
    must: boolean,
  ): Spot | null {
    const h = px * 1.15;
    const L = Math.max(scene.inset, clip?.x ?? -Infinity),
      R = Math.min(W, clip ? clip.x + clip.w : Infinity),
      T = Math.max(60, clip?.y ?? -Infinity),
      B = Math.min(H - 70, clip ? clip.y + clip.h : Infinity);
    const mine = seen
      .map(([p, q]) => {
        const x0 = clamp(Math.min(p[0], q[0]), L, Math.max(L, R)),
          x1 = clamp(Math.max(p[0], q[0]), L, Math.max(L, R)),
          y0 = clamp(Math.min(p[1], q[1]), T, Math.max(T, B)),
          y1 = clamp(Math.max(p[1], q[1]), T, Math.max(T, B)),
          flat = Math.abs(p[0] - q[0]) > Math.abs(p[1] - q[1]);
        return { x: (x0 + x1) / 2, y: (y0 + y1) / 2, len: flat ? x1 - x0 : y1 - y0, flat };
      })
      .sort((a, b) => b.len - a.len);
    /** The label with its middle at a point. */
    const at = (x: number, y: number, up: boolean, flat: boolean, len: number): Spot => {
      const [bw, bh] = up ? [h, w] : [w, h];
      if (flat && len < w + px * 2) y -= px * 1.1; // too short to break the line: sit above it
      const spot = { x: x - bw / 2, y: y - bh / 2, w: bw, h: bh, up, back: null as Rect | null };
      if (!flat || len >= w + px * 2) spot.back = { x: spot.x, y: spot.y, w: bw, h: bh };
      return spot;
    };
    let second: Spot | null = null;
    for (const { x, y, len, flat } of mine) {
      if (len <= 0 && !must) continue;
      if (flat && len < w * 0.8) continue;
      for (const up of flat ? [false] : [false, true]) {
        const size = flat || up ? w : h;
        if (!flat && len < size) continue;
        const spare = (len - size) / 2;
        // The middle first, then further and further to either side.
        for (const t of spare > size * 0.3 ? [0, 0.3, -0.3, 0.6, -0.6, 0.9, -0.9] : [0]) {
          const spot = at(x + (flat ? t * spare : 0), y + (flat ? 0 : t * spare), up, flat, len);
          // A little may slip under the boxes at either end of a short arrow.
          const m = flat ? w * 0.12 : 0,
            core = { x: spot.x + m, y: spot.y, w: spot.w - 2 * m, h: spot.h };
          if (boxes.some((r) => touch(r, core)) || taken.some((r) => touch(r, spot))) continue;
          let crossed = false,
            covers = false;
          for (const [o, p, q] of pieces) {
            if (
              o === e ||
              Math.max(p[0], q[0]) <= spot.x ||
              Math.min(p[0], q[0]) >= spot.x + spot.w ||
              Math.max(p[1], q[1]) <= spot.y ||
              Math.min(p[1], q[1]) >= spot.y + spot.h
            )
              continue;
            if (Math.abs(p[0] - q[0]) > Math.abs(p[1] - q[1]) === flat) {
              covers = true; // it would sit on an arrow beside this one, and look like that one's label
              break;
            }
            crossed = true;
          }
          if (covers) continue;
          if (!crossed) return spot;
          second ??= spot;
        }
      }
    }
    if (second || !must) return second;
    const { x, y, len, flat } = mine[0];
    return at(x, y, false, flat, len);
  }

  let start = scene.cam.f;
  while (D.up(start) && !(at.covers(at.rect(start)) && at.openness(start) === 1)) start = D.up(start)!;
  const top = see(start, 1)!;
  return { scene, where: at, top, shown, paths: paths.found, hits };
}
