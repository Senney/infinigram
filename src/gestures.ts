// Everything that can be done by pressing on the canvas and moving, one function for each. Each gives an object that
// says what to do on every move and at the end, and what to draw meanwhile. pointer.ts decides which one a press starts.
import { carried, removeDot, shifted, straighten, toUnits, type Dot } from './bend';
import { pan, space, view } from './camera';
import { between, make, scaled } from './edit';
import { boundsOf, canLink, hit, rect, room } from './geometry';
import { isInk, isLeaf, isWords, kindOf, labelOf, nextIn } from './kinds';
import { UNIT, type Box, type Edge } from './model';
import { rename, setTool, typeAt } from './panels';
import { Preview, type Tweak } from './preview';
import type { Pt, Rect } from './routes';
import { shapeOf } from './shapes';
import { context, g, ring } from './stage';
import { change, isRoot, select, up } from './store';
import { look } from './theme';
import { $, clamp, uid } from './util';

/** Where the pointer is now. */
export interface Point {
  x: number;
  y: number;
  /** The places since the last move, for drawing by hand. A fast pointer has several. */
  all: Pt[];
  shift: boolean;
  alt: boolean;
}
export interface Gesture {
  /** The pointer's shape while moving, if it changes. */
  cursor?: string;
  /** The selected arrow keeps its dots meanwhile. */
  dots?: boolean;
  /** The pointer went somewhere. The first few pixels do not count, so that a click is not a move. */
  move(to: Point): void;
  /** Let go, after moving. */
  drop?(): void;
  /** Called off after moving, such as by a second finger. Nothing may be left changed. */
  cancel?(): void;
  /** Let go without having moved. again() tells whether it makes a double-click. Without this, it selects or opens
   *  what is there. */
  click?(again: () => boolean): void;
  /** Draws over the diagram, in the colour of the selection. */
  draw?(): void;
}

type Guide = [number, number, number, number];
function drawGuides(guides: Guide[]) {
  g.lineWidth = 1;
  for (const [a, b, c, d] of guides) {
    g.beginPath();
    g.moveTo(a, b);
    g.lineTo(c, d);
    g.stroke();
  }
}
/** The frame between where a drag started and where it is. */
function frameFrom(x: number, y: number) {
  const b: Rect = { x, y, w: 0, h: 0 };
  return {
    b,
    move: (to: Point) =>
      void Object.assign(b, {
        x: Math.min(x, to.x),
        y: Math.min(y, to.y),
        w: Math.abs(to.x - x),
        h: Math.abs(to.y - y),
      }),
    draw() {
      g.lineWidth = 2;
      g.setLineDash([7, 5]);
      context.strokeRect(b.x, b.y, b.w, b.h);
      g.setLineDash([]);
    },
  };
}

// ---------- looking around and selecting ----------
export function panning(x: number, y: number): Gesture {
  return {
    cursor: 'grabbing',
    dots: true,
    move(to) {
      pan(to.x - x, to.y - y);
      ({ x, y } = to);
    },
  };
}

/** Selects what is wholly inside a frame. */
export function framing(x: number, y: number): Gesture {
  const { b, move, draw } = frameFrom(x, y);
  return {
    move,
    draw,
    drop: () =>
      select(
        room(b.x, b.y).kids.filter((k) => {
          const r = rect(k);
          return r.x >= b.x && r.y >= b.y && r.x + r.w <= b.x + b.w && r.y + r.h <= b.y + b.h;
        }),
      ),
  };
}

// ---------- changing what is there ----------
/** Lines up edges and middles with the neighbours. Returns how far to shift, and the guide lines to show. */
function snap(b: Rect, skip: Box[], p: Box): [Pt, Guide[]] {
  const shift: Pt = [0, 0],
    guides: Guide[] = [];
  if (p.kids.length > 400) return [shift, guides];
  let bx = 6,
    by = 6;
  for (const q of p.kids) {
    if (skip.includes(q) || isInk(q.kind)) continue;
    const r = rect(q);
    if (r.x > view.W || r.y > view.H || r.x + r.w < 0 || r.y + r.h < 0) continue;
    for (const [a, c] of [
      [0, 0],
      [0, 1],
      [1, 0],
      [1, 1],
      [0.5, 0.5],
    ]) {
      const dx = r.x + r.w * c - (b.x + b.w * a),
        dy = r.y + r.h * c - (b.y + b.h * a);
      if (Math.abs(dx) < bx) {
        bx = Math.abs(dx);
        shift[0] = dx;
        guides[0] = [r.x + r.w * c, Math.min(r.y, b.y), r.x + r.w * c, Math.max(r.y + r.h, b.y + b.h)];
      }
      if (Math.abs(dy) < by) {
        by = Math.abs(dy);
        shift[1] = dy;
        guides[1] = [Math.min(r.x, b.x), r.y + r.h * c, Math.max(r.x + r.w, b.x + b.w), r.y + r.h * c];
      }
    }
  }
  return [shift, guides.filter(Boolean)];
}

/** pick is a closed box that becomes selected once it moves. */
export function moving(x: number, y: number, ns: Box[], pick?: Box): Gesture {
  const was = ns.map((n) => ({ id: n.id, x: n.x, y: n.y, k: space(up(n)!).k })),
    along = carried(ns),
    preview = new Preview();
  const shift = (dx: number, dy: number) =>
    preview.show([
      ...along.map(({ e, via, k }): Tweak => ({ t: 'eset', id: e.id, v: { via: shifted(via, dx, dy, k) } })),
      ...was.map((o): Tweak => ({ t: 'set', id: o.id, v: { x: o.x + dx / o.k, y: o.y + dy / o.k } })),
    ]);
  /** The open box that they would drop into. */
  let into: Box | null = null,
    guides: Guide[] = [];
  return {
    move(to) {
      if (pick) select(pick);
      pick = undefined;
      const dx = to.x - x,
        dy = to.y - y;
      shift(dx, dy);
      const dest = room(to.x, to.y, (k) => ns.includes(k));
      into = ns.every((n) => up(n) !== dest) ? dest : null;
      guides = [];
      if (to.alt || into) return;
      const [by, lines] = snap(boundsOf(ns), ns, up(ns[0])!);
      shift(dx + by[0], dy + by[1]);
      guides = lines;
    },
    drop() {
      if (!into) return preview.keep();
      const { id } = into;
      preview.keep([
        ...preview.tweaks.filter((o) => o.t === 'eset'),
        ...ns.map((n) => ({ t: 'mv' as const, id: n.id, p: id, v: scaled(n, between(up(n)!, into!)) })),
      ]);
    },
    cancel: () => preview.takeBack(),
    draw() {
      drawGuides(guides);
      if (!into) return;
      g.lineWidth = 3;
      ring(rect(into), -4);
    },
  };
}

export function resizing(x: number, y: number, n: Box): Gesture {
  const { w, h, fs } = n,
    { k } = space(up(n)!),
    /** How far down its contents reach, for each unit of its width. */
    need = n.kids.reduce((m, q) => Math.max(m, q.y + q.h), 0) / UNIT,
    preview = new Preview();
  return {
    move(to) {
      const wide = Math.max(w + (to.x - x) / k, 12 / k),
        v: Partial<Box> =
          to.shift || isWords(n.kind) || shapeOf(n).bare
            ? { w: wide, h: (h * wide) / w, ...(fs ? { fs: (fs * wide) / w } : {}) }
            : { w: wide, h: Math.max(h + (to.y - y) / k, 12 / k, need * wide) };
      preview.show([{ t: 'set', id: n.id, v }]);
    },
    drop: () => preview.keep(),
    cancel: () => preview.takeBack(),
  };
}

/** Pulls an arrow to somewhere it has to pass. */
export function steering(x: number, y: number, e: Edge, dot: Dot): Gesture {
  const { via = [] } = e,
    preview = new Preview();
  const put = (at: Pt) =>
    preview.show([{ t: 'eset', id: e.id, v: { via: via.toSpliced(dot.i, dot.solid ? 1 : 0, toUnits(e, at)) } }]);
  let guides: Guide[] = [];
  return {
    cursor: 'move',
    dots: true,
    move(to) {
      const at: Pt = [dot.at[0] + to.x - x, dot.at[1] + to.y - y];
      put(at);
      const line = straighten(e, dot.i, at);
      guides = to.alt ? [] : line.guides;
      if (!to.alt) put(line.at);
    },
    drop: () => preview.keep(),
    cancel: () => preview.takeBack(),
    click: (again) => void (again() && dot.solid && removeDot(e, dot.i)),
    draw: () => drawGuides(guides),
  };
}

// ---------- making something new ----------
function drawn(b: Rect) {
  if (b.w <= 8 || b.h <= 8) return;
  let p = room(b.x + b.w / 2, b.y + b.h / 2);
  for (
    let r = rect(p);
    up(p) && (b.x < r.x || b.y < r.y || b.x + b.w > r.x + r.w || b.y + b.h > r.y + r.h);
    r = rect(p)
  )
    p = up(p)!;
  const s = space(p),
    like = isRoot(p) && p.kids.find((k) => kindOf(k.kind).spreads),
    kind = like ? like.kind : nextIn(p.kind);
  const n = make(kind, {
    name: 'New ' + labelOf(kind).toLowerCase(),
    x: (b.x - s.x) / s.k,
    y: (b.y - s.y) / s.k,
    w: b.w / s.k,
    h: b.h / s.k,
  });
  change([{ t: 'add', p: p.id, n }]);
  setTool('v');
  select(n);
  rename(n);
}

export function drawing(x: number, y: number): Gesture {
  const { b, move, draw } = frameFrom(x, y);
  return { move, draw, drop: () => drawn(b) };
}

function inked(p: Box, pts: Pt[]) {
  if (pts.length < 2) return;
  const s = space(p),
    xs = pts.map((q) => q[0]),
    ys = pts.map((q) => q[1]),
    x0 = Math.min(...xs),
    y0 = Math.min(...ys),
    w = Math.max(Math.max(...xs) - x0, 4),
    h = Math.max(Math.max(...ys) - y0, 4);
  const n = make('ink', {
    x: (x0 - s.x) / s.k,
    y: (y0 - s.y) / s.k,
    w: w / s.k,
    h: h / s.k,
    sw: 2.5 / s.k,
    pts: pts.flatMap(([x, y]) => [((x - x0) / w) * UNIT, ((y - y0) / w) * UNIT].map((v) => +v.toFixed(2))),
  });
  change([{ t: 'add', p: p.id, n }]);
}

/** Draws by hand. */
export function inking(x: number, y: number): Gesture {
  const p = room(x, y),
    pts: Pt[] = [[x, y]];
  return {
    move(to) {
      for (const q of to.all) {
        const l = pts[pts.length - 1];
        if (Math.hypot(q[0] - l[0], q[1] - l[1]) > 1.5) pts.push(q);
      }
    },
    drop: () => inked(p, pts),
    draw() {
      g.strokeStyle = look(p).ink;
      g.lineWidth = 2.5;
      g.lineCap = g.lineJoin = 'round';
      g.beginPath();
      pts.forEach((q, i) => (i ? g.lineTo(...q) : g.moveTo(...q)));
      g.stroke();
    },
  };
}

function linked(from: Box, x: number, y: number) {
  const to = hit(x, y);
  if (canLink(from, to)) {
    const e: Edge = { id: uid(), from: from.id, to: to.id, label: '' };
    change([{ t: 'eadd', e }]);
    setTool('v');
    select([], e);
    $('elabel').focus();
    return;
  }
  // Let go over empty space: make another box like the first one there, already joined.
  const p = up(from)!;
  if (room(x, y) !== p || isLeaf(from.kind)) return;
  const s = space(p),
    n = make(from.kind, {
      name: 'New ' + labelOf(from.kind).toLowerCase(),
      x: (x - s.x) / s.k - from.w / 2,
      y: (y - s.y) / s.k - from.h / 2,
      w: from.w,
      h: from.h,
    });
  if (from.shape) n.shape = from.shape;
  if (shapeOf(from).bare) {
    if (from.icon) n.icon = from.icon;
    if (from.img) n.img = from.img;
  }
  if (!isRoot(p)) {
    n.x = clamp(n.x, 0, Math.max(0, UNIT - n.w));
    n.y = clamp(n.y, 0, Math.max(0, (UNIT * p.h) / p.w - n.h));
  }
  // Straighten it when it is nearly level with, or below, the first box.
  if (Math.abs(n.y - from.y) < from.h * 0.35) n.y = from.y;
  else if (Math.abs(n.x - from.x) < from.w * 0.35) n.x = from.x;
  if (n.x < from.x + from.w && from.x < n.x + n.w && n.y < from.y + from.h && from.y < n.y + n.h) return; // too close: they would overlap
  change([
    { t: 'add', p: p.id, n },
    { t: 'eadd', e: { id: uid(), from: from.id, to: n.id, label: '' } },
  ]);
  setTool('v');
  select(n);
  rename(n);
}

/** Draws an arrow from a box. */
export function linking(x: number, y: number, from: Box): Gesture {
  return {
    move: (to) => void ({ x, y } = to),
    drop: () => linked(from, x, y),
    draw() {
      const r = rect(from),
        to = hit(x, y);
      g.lineWidth = 2.5;
      g.beginPath();
      g.moveTo(r.x + r.w / 2, r.y + r.h / 2);
      g.lineTo(x, y);
      g.stroke();
      ring(r);
      if (canLink(from, to)) ring(rect(to));
    },
  };
}

function startText(x: number, y: number) {
  setTool('v');
  const n = hit(x, y);
  if (isWords(n.kind)) {
    select(n);
    rename(n);
  } else typeAt(room(x, y), x, y);
}

export function writing(x: number, y: number): Gesture {
  const start = () => startText(x, y);
  return { move() {}, drop: start, click: start };
}
