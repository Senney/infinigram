// Mouse, pen and touch on the canvas.
import { carried, grab, removeDot, setVia, shifted, straighten, toUnits, type Dot } from './bend';
import { toggle } from './browse';
import { fly, forget, pan, space, stop, view, wheel, zoomAt } from './camera';
import { between, make, roots, scaled } from './edit';
import {
  boundsOf,
  here,
  canLink,
  handles,
  hit,
  hitEdge,
  movable,
  openness,
  rect,
  room,
  showsHandles,
} from './geometry';
import { isInk, isLeaf, isWords, kindOf, labelOf, nextIn } from './kinds';
import { UNIT, type Box, type Edge, type Op } from './model';
import { closeEdit, contextMenu, rename, setTool, typeAt, ui } from './panels';
import type { Rect } from './routes';
import { shapeOf } from './shapes';
import { change, isRoot, select, store, up } from './store';
import { $, clamp, uid } from './util';

type Mode = 'pan' | 'draw' | 'band' | 'link' | 'ink' | 'text' | 'move' | 'size' | 'bend';
interface Was {
  x: number;
  y: number;
  w: number;
  h: number;
  fs?: number;
  k: number;
}
interface Drag {
  mode: Mode;
  x: number;
  y: number; // where it started
  px: number;
  py: number; // where it is
  moved: boolean;
  shift: boolean;
  n: Box;
  box?: Rect;
  p?: Box;
  pts?: [number, number][];
  ns?: Box[];
  was?: Was[];
  /** Arrows that move along with the boxes. */
  along?: ReturnType<typeof carried>;
  /** The arrow being steered, the dot in hand, and its points before that. */
  bend?: { e: Edge; dot: Dot; via: Edge['via'] };
  /** A closed box that becomes selected once it moves. */
  pick?: Box | null;
  /** The open box that the moved ones would drop into. */
  into?: Box | null;
  guides?: [number, number, number, number][] | null;
}
export const pointer = { drag: null as Drag | null, at: [400, 300] as [number, number], space: false };

const canvas = $<HTMLCanvasElement>('c');
const touches = new Map<number, [number, number]>();
let pinch: { d: number; x: number; y: number } | null = null;
let tap: { t: number; x: number; y: number } | null = null;
const at = (e: MouseEvent): [number, number] => {
  const r = canvas.getBoundingClientRect();
  return [e.clientX - r.left, e.clientY - r.top];
};
const single = () => (store.S.length === 1 && movable(store.S[0]) ? store.S[0] : null);
const onHandle = (x: number, y: number, near: number) => {
  const n = single();
  return n && showsHandles(n) && handles(n).some(([a, b]) => Math.hypot(a - x, b - y) < near) ? n : null;
};

function down(e: PointerEvent) {
  if (e.button > 1) return;
  stop();
  toggle('menu', false);
  canvas.focus({ preventScroll: true });
  canvas.setPointerCapture(e.pointerId);
  const [x, y] = at(e);
  touches.set(e.pointerId, [x, y]);
  if (touches.size === 2) {
    finish(true);
    const [a, b] = [...touches.values()];
    pinch = { d: Math.hypot(a[0] - b[0], a[1] - b[1]), x: (a[0] + b[0]) / 2, y: (a[1] + b[1]) / 2 };
    return;
  }
  if (e.button === 1) e.preventDefault();
  const n = hit(x, y),
    d: Drag = (pointer.drag = { mode: 'pan', x, y, px: x, py: y, moved: false, n, shift: e.shiftKey });
  if (e.button === 1 || pointer.space || store.truth) return; // suggested changes can only be looked at
  if (ui.tool === 'b') {
    d.mode = 'draw';
    d.box = { x, y, w: 0, h: 0 };
    return;
  }
  if (ui.tool === 'a') {
    if (up(n)) d.mode = 'link';
    return;
  }
  if (ui.tool === 'p') {
    d.mode = 'ink';
    d.p = room(x, y);
    d.pts = [[x, y]];
    return;
  }
  if (ui.tool === 't') {
    d.mode = 'text';
    return;
  }
  const dot = grab(x, y, e.pointerType === 'touch' ? 24 : 10);
  if (dot && store.edge) {
    d.mode = 'bend';
    d.bend = { e: store.edge, dot, via: store.edge.via };
    return;
  }
  const one = single(),
    r = one && rect(one),
    near = e.pointerType === 'touch' ? 24 : 13,
    from = onHandle(x, y, near);
  if (one && r && !isInk(one.kind) && Math.hypot(r.x + r.w - x, r.y + r.h - y) < near) {
    d.mode = 'size';
    d.ns = [one];
  } else if (from) {
    d.mode = 'link';
    d.n = from;
  } else if (e.shiftKey) {
    d.mode = 'band';
    d.box = { x, y, w: 0, h: 0 };
  } else if (store.S.some((s) => store.D.inside(n, s) && movable(s))) {
    d.mode = 'move';
    d.ns = roots();
  }
  // A closed box moves straight away. An open one pans until it is selected.
  else if (up(n) && openness(n) < 0.5 && movable(n) && !hitEdge(x, y)) {
    d.mode = 'move';
    d.ns = [n];
    d.pick = n;
  }
  d.was = d.ns?.map((s) => ({ x: s.x, y: s.y, w: s.w, h: s.h, ...(s.fs ? { fs: s.fs } : {}), k: space(up(s)!).k }));
  if (d.mode === 'move') d.along = carried(d.ns!);
}

/** Lines up edges and middles with the neighbours. Returns how far to shift, and the guide lines to show. */
function snap(b: Rect, skip: Box[], p: Box): [[number, number], [number, number, number, number][]] {
  const shift: [number, number] = [0, 0],
    guides: [number, number, number, number][] = [];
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

function move(e: PointerEvent) {
  const [x, y] = at(e);
  pointer.at = [x, y];
  if (!touches.has(e.pointerId)) {
    if (ui.tool === 'v')
      canvas.style.cursor = pointer.space
        ? 'grab'
        : onHandle(x, y, 13)
          ? 'crosshair'
          : grab(x, y, 10)
            ? 'move'
            : 'default';
    return;
  }
  touches.set(e.pointerId, [x, y]);
  if (pinch && touches.size >= 2) {
    const [a, b] = [...touches.values()],
      d = Math.hypot(a[0] - b[0], a[1] - b[1]),
      mx = (a[0] + b[0]) / 2,
      my = (a[1] + b[1]) / 2;
    pan(mx - pinch.x, my - pinch.y);
    if (pinch.d > 0 && d > 0) zoomAt(mx, my, d / pinch.d);
    pinch = { d, x: mx, y: my };
    return;
  }
  const d = pointer.drag;
  if (!d || (!d.moved && Math.hypot(x - d.x, y - d.y) < 4)) return;
  d.moved = true;
  switch (d.mode) {
    case 'pan':
      pan(x - d.px, y - d.py);
      canvas.style.cursor = 'grabbing';
      break;
    case 'draw':
    case 'band':
      d.box = { x: Math.min(x, d.x), y: Math.min(y, d.y), w: Math.abs(x - d.x), h: Math.abs(y - d.y) };
      break;
    case 'ink': {
      const all = e.getCoalescedEvents?.() ?? [];
      for (const q of all.length ? all : [e]) {
        const p = at(q),
          l = d.pts![d.pts!.length - 1];
        if (Math.hypot(p[0] - l[0], p[1] - l[1]) > 1.5) d.pts!.push(p);
      }
      break;
    }
    case 'move': {
      if (d.pick) {
        const n = d.pick;
        d.pick = null;
        select(n);
      }
      const ns = d.ns!,
        shift = (dx: number, dy: number) => {
          ns.forEach((n, i) => {
            const o = d.was![i];
            n.x = o.x + dx / o.k;
            n.y = o.y + dy / o.k;
          });
          for (const { e, via, k } of d.along!) e.via = shifted(via, dx, dy, k);
          forget();
        };
      shift(x - d.x, y - d.y);
      const p = up(ns[0])!,
        dest = room(x, y, (k) => ns.includes(k));
      d.into = ns.every((n) => up(n) !== dest) ? dest : null;
      d.guides = null;
      if (!e.altKey && !d.into) {
        const [by, lines] = snap(boundsOf(ns), ns, p);
        shift(x - d.x + by[0], y - d.y + by[1]);
        d.guides = lines;
      }
      break;
    }
    case 'bend': {
      const { e: edge, dot, via } = d.bend!,
        to: [number, number] = [dot.at[0] + x - d.x, dot.at[1] + y - d.y],
        put = (at: [number, number]) => (edge.via = (via ?? []).toSpliced(dot.i, dot.solid ? 1 : 0, toUnits(edge, at)));
      put(to);
      const line = straighten(edge, dot.i, to);
      d.guides = e.altKey ? null : line.guides;
      if (!e.altKey) put(line.at);
      canvas.style.cursor = 'move';
      break;
    }
    case 'size': {
      const n = d.ns![0],
        o = d.was![0],
        w = Math.max(o.w + (x - d.x) / o.k, 12 / o.k);
      if (e.shiftKey || isWords(n.kind) || shapeOf(n).bare) {
        n.w = w;
        n.h = (o.h * w) / o.w;
        if (o.fs) n.fs = (o.fs * w) / o.w;
      } else {
        const need = n.kids.reduce((m, k) => Math.max(m, k.y + k.h), 0);
        n.w = w;
        n.h = Math.max(o.h + (y - d.y) / o.k, 12 / o.k, (need * w) / UNIT);
      } // never shorter than what is inside
      forget();
    }
  }
  d.px = x;
  d.py = y;
  view.draw();
}

function finish(cancel: boolean) {
  const d = pointer.drag;
  pointer.drag = null;
  setTool(ui.tool);
  view.draw();
  if (!d) return;
  if (d.bend && d.moved) {
    // The points were changed directly while dragging. Put them back, then make the same change as one undo step.
    const { e, via } = d.bend,
      now = e.via;
    if (via) e.via = via;
    else delete e.via;
    if (!cancel) setVia(e, now);
    return;
  }
  if (d.ns && d.moved && d.was) return dropped(d, d.ns, d.was, cancel);
  if (cancel) return;
  if (!d.moved) {
    if (d.mode === 'text') startText(d);
    else if (ui.tool === 'v' || store.truth) clicked(d);
    return;
  }
  switch (d.mode) {
    case 'draw':
      return drawn(d.box!);
    case 'ink':
      return inked(d.p!, d.pts!);
    case 'link':
      return linked(d);
    case 'text':
      return startText(d);
    case 'band': {
      const b = d.box!;
      return select(
        room(b.x, b.y).kids.filter((k) => {
          const r = rect(k);
          return r.x >= b.x && r.y >= b.y && r.x + r.w <= b.x + b.w && r.y + r.h <= b.y + b.h;
        }),
      );
    }
  }
}
/** The boxes were moved directly while dragging. Put them back, then make the same change as one undo step. */
function dropped(d: Drag, ns: Box[], was: Was[], cancel: boolean) {
  forget();
  const lines = (d.along ?? []).map(({ e, via }): Op => {
    const now = e.via;
    e.via = via;
    return { t: 'eset', id: e.id, v: { via: now } };
  });
  const ops = ns.map((n): Op =>
    d.into
      ? { t: 'mv', id: n.id, p: d.into.id, v: scaled(n, between(up(n)!, d.into)) }
      : { t: 'set', id: n.id, v: { x: n.x, y: n.y, w: n.w, h: n.h, ...(n.fs ? { fs: n.fs } : {}) } },
  );
  ns.forEach((n, i) => {
    const { k: _, ...o } = was[i];
    Object.assign(n, o);
  });
  forget();
  if (!cancel) change([...lines, ...ops]);
}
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
function inked(p: Box, pts: [number, number][]) {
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
function linked(d: Drag) {
  const to = hit(d.px, d.py);
  if (canLink(d.n, to)) {
    const e: Edge = { id: uid(), from: d.n.id, to: to.id, label: '' };
    change([{ t: 'eadd', e }]);
    setTool('v');
    select([], e);
    $('elabel').focus();
    return;
  }
  // Let go over empty space: make another box like the first one there, already joined.
  const from = d.n,
    p = up(from)!;
  if (room(d.px, d.py) !== p || isLeaf(from.kind)) return;
  const s = space(p),
    n = make(from.kind, {
      name: 'New ' + labelOf(from.kind).toLowerCase(),
      x: (d.px - s.x) / s.k - from.w / 2,
      y: (d.py - s.y) / s.k - from.h / 2,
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
function startText(d: Drag) {
  setTool('v');
  const n = hit(d.x, d.y);
  if (isWords(n.kind)) {
    select(n);
    rename(n);
  } else typeAt(room(d.x, d.y), d.x, d.y);
}
function clicked(d: Drag) {
  const n = hit(d.x, d.y),
    now = performance.now(),
    edge = n === store.D.root || openness(n) >= 0.5 ? hitEdge(d.x, d.y) : null;
  if (tap && now - tap.t < 380 && Math.hypot(d.x - tap.x, d.y - tap.y) < 24) {
    tap = null;
    if (d.bend) {
      if (d.bend.dot.solid) removeDot(d.bend.e, d.bend.dot.i);
      return;
    }
    if (isLeaf(n.kind)) {
      if (store.truth) return;
      select(n);
      rename(n);
    } else {
      select([]);
      void fly(n);
    }
    return;
  }
  tap = { t: now, x: d.x, y: d.y };
  if (d.bend) return;
  if (d.shift && up(n)) select(store.S.includes(n) ? store.S.filter((q) => q !== n) : [...store.S, n]);
  else if (edge) select([], edge);
  else select(movable(n) ? n : []);
}

export function initPointer() {
  canvas.addEventListener('pointerdown', down);
  canvas.addEventListener('pointermove', move);
  canvas.addEventListener('pointerup', (e) => {
    touches.delete(e.pointerId);
    if (pinch) {
      if (touches.size < 2) {
        pinch = null;
        touches.clear();
      }
      return;
    }
    finish(false);
  });
  canvas.addEventListener('pointercancel', (e) => {
    touches.delete(e.pointerId);
    pinch = null;
    finish(true);
  });
  canvas.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    closeEdit(true);
    stop();
    const [x, y] = at(e),
      n = hit(x, y),
      dot = grab(x, y, 10),
      edge = dot ? store.edge : openness(n) >= 0.5 ? hitEdge(x, y) : null;
    if (edge) select([], edge);
    else if (!store.S.some((s) => store.D.inside(n, s))) select(n !== here() && movable(n) ? n : []);
    contextMenu(e.clientX, e.clientY, edge ? grab(x, y, 10) : null);
  });
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      closeEdit(true);
      toggle('ctx', false);
      wheel(e, ...at(e), ui.wheelPans);
    },
    { passive: false },
  );
}
