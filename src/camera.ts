// The camera is held in the units of one box (cam.f). Crossing into or out of a box re-bases it there,
// so the numbers stay small and zoom has no numeric floor.
import { isLeaf } from './library';
import { UNIT, interiorH, type Box } from './model';
import { isRoot, store, up } from './store';
import { clamp } from './util';

export interface Camera {
  f: Box;
  x: number;
  y: number;
  k: number;
}
interface Space {
  x: number;
  y: number;
  k: number;
}

export const view = {
  W: 800,
  H: 600,
  cam: null as unknown as Camera,
  /** Space taken by the panel on the left. */
  inset: 0,
  /** Space taken by the suggested changes bar at the bottom. */
  foot: 0,
  /** Set by the renderer. */
  draw: () => {},
  touring: 0,
};
let memo = new Map<Box, Space>(); // screen positions worked out for this view
export const forget = () => void (memo = new Map());

function outOf(c: Camera): Camera {
  const n = c.f,
    s = n.w / UNIT;
  return { f: up(n)!, x: n.x + c.x * s, y: n.y + c.y * s, k: c.k / s };
}
function into(c: Camera, n: Box): Camera {
  const s = n.w / UNIT;
  return { f: n, x: (c.x - n.x) / s, y: (c.y - n.y) / s, k: c.k * s };
}

export function rebase() {
  forget();
  let c = view.cam;
  for (;;) {
    const hw = view.W / 2 / c.k,
      hh = view.H / 2 / c.k;
    if (up(c.f) && (c.x - hw < 0 || c.y - hh < 0 || c.x + hw > UNIT || c.y + hh > interiorH(c.f))) c = outOf(c);
    else break;
  }
  for (;;) {
    const hw = view.W / 2 / c.k,
      hh = view.H / 2 / c.k;
    const n = c.f.kids.find(
      (q) => !isLeaf(q.kind) && c.x - hw >= q.x && c.y - hh >= q.y && c.x + hw <= q.x + q.w && c.y + hh <= q.y + q.h,
    );
    if (!n) break;
    c = into(c, n);
  }
  if (isRoot(c.f)) {
    const b = extent(c.f);
    c = {
      ...c,
      k: Math.max(c.k, Math.min(view.W / b.w, view.H / b.h) * 0.3),
      x: clamp(c.x, b.x - b.w * 0.6, b.x + b.w * 1.6),
      y: clamp(c.y, b.y - b.h * 0.6, b.y + b.h * 1.6),
    };
  }
  view.cam = c;
}

// The outermost canvas has no walls: its extent is wherever its boxes are.
let extRev = -1,
  extOf: unknown,
  ext = { x: 0, y: 0, w: UNIT, h: UNIT };
export function extent(n: Box) {
  if (!isRoot(n)) return { x: 0, y: 0, w: UNIT, h: interiorH(n) };
  if (extRev === store.D.rev && extOf === store.D) return ext;
  extRev = store.D.rev;
  extOf = store.D;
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
  return (ext = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
}

/** The camera that fits a box in the window. */
export function frame(n: Box): Camera {
  if (isLeaf(n.kind)) n = up(n)!;
  const top = 64,
    bottom = 76 + view.foot,
    L = view.inset,
    b = extent(n),
    m = isRoot(n) ? 0.98 : 0.93;
  // A very small window has no room left over, and a zoom of zero or less could never recover.
  const k = Math.min((Math.max(40, view.W - L) * m) / b.w, (Math.max(40, view.H - top - bottom) * m) / b.h);
  return { f: n, x: b.x + b.w / 2 - L / 2 / k, y: b.y + b.h / 2 - (top - bottom) / 2 / k, k };
}
export const isFitted = () => isRoot(view.cam.f) && Math.abs(view.cam.k / frame(store.D.root).k - 1) < 0.01;

export function look(at: Camera) {
  view.cam = at;
  rebase();
  view.draw();
}
export function zoomAt(px: number, py: number, z: number) {
  stop();
  const c = { ...view.cam };
  const wx = c.x + (px - view.W / 2) / c.k,
    wy = c.y + (py - view.H / 2) / c.k;
  c.k *= z;
  c.x = wx - (px - view.W / 2) / c.k;
  c.y = wy - (py - view.H / 2) / c.k;
  look(c);
}
export function pan(dx: number, dy: number) {
  const c = view.cam;
  look({ ...c, x: c.x - dx / c.k, y: c.y - dy / c.k });
}
/** Scrolling and trackpad pinches, at a point on the canvas. */
export function wheel(e: WheelEvent, x: number, y: number, pans = false) {
  const u = e.deltaMode === 1 ? 18 : e.deltaMode === 2 ? 300 : 1;
  if (e.ctrlKey || e.metaKey || (!pans && !e.shiftKey))
    return zoomAt(
      x,
      y,
      Math.exp(-clamp(e.deltaY * u, -160, 160) * (e.ctrlKey && Math.abs(e.deltaY) < 50 ? 0.01 : 0.0022)),
    );
  stop();
  const sideways = e.shiftKey && !e.deltaX;
  pan(-(sideways ? e.deltaY : e.deltaX) * u, -(sideways ? 0 : e.deltaY) * u);
}

// ---------- flying ----------
const calm = matchMedia('(prefers-reduced-motion:reduce)');
let flight: { raf: number; done: (arrived: boolean) => void } | null = null;
function land() {
  if (!flight) return;
  cancelAnimationFrame(flight.raf);
  flight.done(false);
  flight = null;
}
export function stop() {
  land();
  view.touring = 0;
}

/** Long trips go in stages, so each stage is worked out close to where it happens. */
export async function fly(n: Box): Promise<boolean> {
  land();
  if (isLeaf(n.kind)) n = up(n)!;
  const { D } = store,
    MAX = 5;
  const a = D.path(view.cam.f),
    b = D.path(n),
    top = D.shared(view.cam.f, n),
    i = a.indexOf(top),
    stops: Box[] = [];
  for (let d = a.length - 1 - MAX; d > i; d -= MAX) stops.push(a[d]);
  if (stops.length) stops.push(top);
  for (let d = i + MAX; d < b.length - 1; d += MAX) stops.push(b[d]);
  stops.push(n);
  for (const s of stops) if (!(await hop(s))) return false;
  return true;
}

/** Smooth zoom and pan path (van Wijk and Nuij, 2003), worked out in the nearest shared parent. */
function hop(n: Box) {
  return new Promise<boolean>((done) => {
    const to = frame(n);
    if (calm.matches) {
      look(to);
      return done(true);
    }
    const a = store.D.shared(view.cam.f, n);
    const bring = (c: Camera) => {
      while (c.f !== a) c = outOf(c);
      return c;
    };
    const p = bring({ ...view.cam }),
      q = bring(to);
    const w0 = view.W / p.k,
      w1 = view.W / q.k,
      dx = q.x - p.x,
      dy = q.y - p.y,
      d2 = dx * dx + dy * dy,
      d = Math.sqrt(d2),
      R = 1.3;
    let len: number, at: (s: number) => [number, number];
    if (d < Math.min(w0, w1) * 1e-3) {
      len = Math.log(w0 / w1) / R;
      at = (s) => [len ? s / len : 1, w0 * Math.exp(-R * s)];
    } else {
      const b0 = (w1 * w1 - w0 * w0 + R ** 4 * d2) / (2 * w0 * R * R * d),
        b1 = (w1 * w1 - w0 * w0 - R ** 4 * d2) / (2 * w1 * R * R * d);
      const r0 = -Math.asinh(b0),
        r1 = -Math.asinh(b1),
        ch = Math.cosh(r0),
        sh = Math.sinh(r0);
      len = (r1 - r0) / R;
      at = (s) => [(w0 / (R * R * d)) * (ch * Math.tanh(R * s + r0) - sh), (w0 * ch) / Math.cosh(R * s + r0)];
    }
    const T = clamp(Math.abs(len) * 420, 300, 2600);
    let t0: number | undefined;
    const tick = (t: number) => {
      t0 ??= t;
      const u = clamp((t - t0) / T, 0, 1);
      if (u === 1) view.cam = to;
      else {
        const e = u < 0.5 ? 2 * u * u : 1 - 2 * (1 - u) * (1 - u),
          [f, w] = at(e * len);
        view.cam = { f: a, x: p.x + dx * f, y: p.y + dy * f, k: view.W / w };
      }
      rebase();
      view.draw();
      if (u < 1) flight!.raf = requestAnimationFrame(tick);
      else {
        flight = null;
        done(true);
      }
    };
    flight = { done, raf: requestAnimationFrame(tick) };
  });
}

/** Where the inside of n starts on screen, and pixels per unit there. */
export function space(n: Box): Space {
  let r = memo.get(n);
  if (r) return r;
  let c = view.cam.f,
    s = memo.get(c);
  if (!s)
    memo.set(
      c,
      (s = { x: view.W / 2 - view.cam.x * view.cam.k, y: view.H / 2 - view.cam.y * view.cam.k, k: view.cam.k }),
    );
  if (n === c) return s;
  if (!memo.has(store.D.root))
    for (let p = up(c); p; c = p, p = up(c)) {
      const k: number = s.k / (c.w / UNIT);
      memo.set(p, (s = { k, x: s.x - c.x * k, y: s.y - c.y * k }));
    }
  r = memo.get(n);
  if (r) return r;
  const p = space(up(n)!);
  memo.set(n, (r = { x: p.x + n.x * p.k, y: p.y + n.y * p.k, k: (p.k * n.w) / UNIT }));
  return r;
}
