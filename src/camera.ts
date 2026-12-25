// What the person is looking at: zoom, pan and flying. The working out is in where.ts.
import { isLeaf } from './kinds';
import type { Box } from './model';
import { isRoot, store } from './store';
import { clamp } from './util';
import { Where, extentOf, fit, outOf, settle, type Camera } from './where';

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
let known: Where | null = null;
/** Something moved, so screen positions have to be worked out again. */
export const forget = () => void (known = null);
/** Where everything is in the window now. */
export function where(): Where {
  const { cam, W, H } = view;
  if (!known || known.D !== store.D || known.cam !== cam || known.W !== W || known.H !== H)
    known = new Where(store.D, cam, W, H);
  return known;
}
/** Where the inside of n starts on screen, and pixels per unit there. */
export const space = (n: Box) => where().space(n);

export function rebase() {
  forget();
  view.cam = settle(store.D, view.cam, view.W, view.H);
}
export const extent = (n: Box) => extentOf(store.D, n);
/** The camera that fits a box in the window. */
export const frame = (n: Box): Camera => fit(store.D, n, view);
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
  if (isLeaf(n.kind)) n = store.D.up(n)!;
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
      while (c.f !== a) c = outOf(store.D, c);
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
