// Draws the diagram. Only what is on screen is visited: a closed box skips everything inside it.
import { forget, frame, rebase, space, view } from './camera';
import { anchor, covers, edgeHits, openAt, openness, rect } from './geometry';
import iconData from './icons.json';
import { separate, type Strand } from './lanes';
import { KINDS, isLeaf, isRow, plural } from './library';
import { endsOf, wayOf } from './links';
import { UNIT, interiorH, type Box, type Edge, type End, type Shape } from './model';
import type { Mark } from './propose';
import { route, type Anchor, type Pt, type Rect } from './routes';
import { steer } from './steer';
import { isRoot, store, up } from './store';
import { SvgSurface, onCanvas, type Surface } from './svg';
import { P, look, type Look } from './theme';
import { clamp, lerp, smooth } from './util';

/** name: [path on a 24 by 24 grid, search words] */
export const ICONS = iconData as unknown as Record<string, [string, string]>;
export const SANS = '"Schibsted Grotesk",system-ui,sans-serif';
export const MONO = '"JetBrains Mono",ui-monospace,monospace';

let g: Surface;
let paper: CanvasRenderingContext2D;
/** Suggested changes to point out, by box or arrow id. Null when none are shown. */
export const suggested = { marks: null as Map<string, Mark> | null };
/** Boxes drawn in the last frame. */
export let shown = 0;
/** The box whose text is being typed over. */
export const typing = { n: null as Box | null, open: false };

function font(px: number, weight = 400, mono = false) {
  g.font = `${weight} ${px.toFixed(1)}px ${mono ? MONO : SANS}`;
  g.letterSpacing = mono ? '0.01px' : '0px'; // the tiny spacing turns off joined-up code symbols
}
export function measure(text: string, px: number, weight = 500) {
  paper.font = `${weight} ${px}px ${SANS}`;
  paper.letterSpacing = '0px';
  return paper.measureText(text).width;
}

/** A rounded box. Huge ones are cut to just past the screen, so far-off corners stay exact. */
export function box(s: Surface, x: number, y: number, w: number, h: number, r: number) {
  const m = 60,
    x1 = Math.max(x, -m),
    y1 = Math.max(y, -m),
    x2 = Math.min(x + w, view.W + m),
    y2 = Math.min(y + h, view.H + m);
  s.beginPath();
  s.roundRect(x1, y1, Math.max(0, x2 - x1), Math.max(0, y2 - y1), r);
}

function shapePath(s: Shape | undefined, { x, y, w, h }: Rect) {
  g.beginPath();
  const cx = x + w / 2,
    cy = y + h / 2;
  const poly = (...pts: Pt[]) => {
    pts.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p)));
    g.closePath();
  };
  switch (s) {
    case 'ellipse':
      return g.ellipse(cx, cy, w / 2, h / 2, 0, 0, 2 * Math.PI);
    case 'diamond':
      return poly([cx, y], [x + w, cy], [cx, y + h], [x, cy]);
    case 'hexagon': {
      const d = Math.min(w * 0.16, h * 0.4);
      return poly([x + d, y], [x + w - d, y], [x + w, cy], [x + w - d, y + h], [x + d, y + h], [x, cy]);
    }
    case 'slant': {
      const d = Math.min(w * 0.12, h * 0.4);
      return poly([x + d, y], [x + w, y], [x + w - d, y + h], [x, y + h]);
    }
    case 'pill':
      return g.roundRect(x, y, w, h, Math.min(w, h) / 2);
    case 'cylinder': {
      const e = h * 0.09;
      g.ellipse(cx, y + e, w / 2, e, 0, Math.PI, 2 * Math.PI);
      g.lineTo(x + w, y + h - e);
      g.ellipse(cx, y + h - e, w / 2, e, 0, 0, Math.PI);
      return g.closePath();
    }
    default:
      return g.roundRect(x, y, w, h, Math.min(10, w * 0.03));
  }
}

function wrap(text: string, width: number, max: number) {
  const out: string[] = [];
  for (const para of text.split('\n')) {
    let line = '';
    for (const word of para.split(/ +/)) {
      const next = line ? line + ' ' + word : word;
      if (line && g.measureText(next).width > width) {
        out.push(line);
        line = word;
      } else line = next;
    }
    out.push(line);
    if (out.length >= max) break;
  }
  return out.slice(0, max);
}
function cut(t: string, width: number) {
  if (g.measureText(t).width <= width) return t;
  let a = 0,
    b = t.length;
  while (a < b) {
    const m = (a + b + 1) >> 1;
    if (g.measureText(t.slice(0, m) + '…').width <= width) a = m;
    else b = m - 1;
  }
  return t.slice(0, a) + '…';
}

const MARK: Record<Mark, [string, string]> = {
  add: ['green', '+'],
  change: ['blue', '~'],
  move: ['blue', '→'],
  delete: ['red', '×'],
};
/** What to point out about a box. Something new is marked once, not again on everything in it. */
function noteOn(n: Box): Mark | undefined {
  const m = suggested.marks?.get(n.id),
    p = up(n);
  return !p || (m === 'add' && suggested.marks!.get(p.id) === 'add') ? undefined : m;
}
function noteOnEdge(e: Edge): Mark | undefined {
  const { marks } = suggested,
    m = marks?.get(e.id);
  if (m !== 'add') return m;
  const inside = store.D.path(store.D.shared(...store.D.ends(e)));
  return inside.some((n) => marks!.get(n.id) === 'add') ? undefined : m;
}
let badges: [Rect, Mark, number][] = [];
/** Dashed outlines and a sign on what would change, drawn over everything else. The sign means it never rests on colour alone. */
function paintBadges() {
  for (const [r, m, alpha] of badges) {
    const color = P.pen[MARK[m][0]];
    g.globalAlpha = Math.min(1, alpha * (m === 'delete' ? 2.5 : 1));
    g.strokeStyle = color;
    g.lineWidth = 2.5;
    g.setLineDash([8, 5]);
    box(g, r.x - 4, r.y - 4, r.w + 8, r.h + 8, Math.min(12, r.w * 0.05 + 3));
    g.stroke();
    g.setLineDash([]);
    if (r.w < 36 || r.h < 14) continue;
    g.beginPath();
    g.ellipse(r.x + r.w, r.y, 10, 10, 0, 0, 2 * Math.PI);
    g.fillStyle = color;
    g.fill();
    font(15, 700);
    g.fillStyle = P.bg;
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText(MARK[m][1], r.x + r.w, r.y + 1);
    g.textAlign = 'left';
  }
  g.globalAlpha = 1;
}

const pics = new Map<string, HTMLImageElement>();
export const forgetPictures = () => pics.clear();
function picture(id: string, x: number, y: number, w: number, h: number) {
  let i = pics.get(id);
  if (!i) {
    const a = store.D.assets[id];
    if (!a) return;
    i = new Image();
    i.onload = () => view.draw();
    i.src = a.src;
    pics.set(id, i);
  }
  if (!i.complete || !i.naturalWidth) return;
  const k = Math.min(w / i.naturalWidth, h / i.naturalHeight),
    iw = i.naturalWidth * k,
    ih = i.naturalHeight * k;
  g.image(i, x + (w - iw) / 2, y + (h - ih) / 2, iw, ih);
}
function mark(n: Box, x: number, y: number, w: number, h: number, color: string) {
  if (n.img) return picture(n.img, x, y, w, h);
  const d = n.icon && ICONS[n.icon]?.[0],
    m = Math.min(w, h);
  if (d) g.icon(d, x + (w - m) / 2, y + (h - m) / 2, m, color);
}

function outline(s: Look, width: number, color: string) {
  g.lineWidth = width;
  g.strokeStyle = color;
  if (s.dash) g.setLineDash([6, 4]);
  g.stroke();
  g.setLineDash([]);
}

function paint(n: Box, alpha: number, host: Look) {
  const r = rect(n);
  // The outermost canvas has no walls, so its own rectangle says nothing about where its boxes are.
  const away = r.x > view.W || r.y > view.H || r.x + r.w < 0 || r.y + r.h < 0 || (r.w < 2 && r.h < 2);
  if (away && !isRoot(n)) return;
  shown++;
  const note = noteOn(n);
  if (note === 'delete') alpha *= 0.4;
  if (note) badges.push([r, note, alpha]);
  g.globalAlpha = alpha;
  if (isLeaf(n.kind)) return leaf(n, r, host);
  const root = isRoot(n),
    o = openAt(n, r),
    s = look(n),
    sh = n.shape;
  const head = (Math.min(70, interiorH(n) * 0.2) * r.w) / UNIT;
  if (!root) {
    const thin = isRow(n.kind) ? 0.5 : 1.25;
    if (o > 0) {
      g.globalAlpha = alpha * Math.min(1, sh ? 2 * o : 1);
      box(g, r.x, r.y, r.w, r.h, Math.min(10, r.w * 0.03));
      if (!s.clear) {
        g.fillStyle = s.fill;
        g.fill();
      } else if (n.color) {
        g.globalAlpha *= 0.35;
        g.fillStyle = P.fill[n.color];
        g.fill();
        g.globalAlpha = alpha;
      }
      if (!covers(r)) outline(s, thin, s.clear ? s.dim : P.line);
    }
    if ((sh || !o) && o < 1 && sh !== 'icon') {
      g.globalAlpha = alpha * Math.min(1, 2 - 2 * o);
      shapePath(sh, r);
      if (!s.clear) {
        g.fillStyle = s.fill;
        g.fill();
      }
      if (r.w > 8) {
        outline(s, thin, P.line);
        if (sh === 'cylinder') {
          const e = r.h * 0.09;
          g.beginPath();
          g.ellipse(r.x + r.w / 2, r.y + e, r.w / 2, e, 0, 0, Math.PI);
          g.strokeStyle = s.dim;
          g.stroke();
        }
      }
    }
    if (r.w > 30)
      isRow(n.kind)
        ? rowLabel(n, r, s, Math.min(1, o * 2), head, alpha)
        : label(n, r, s, Math.min(1, o * 2), head, alpha, host);
  }
  if (o <= 0.5) return;
  const a = alpha * (2 * o - 1);
  if (n.code && !n.kids.length) code(n, r, head, a);
  const names: Name[] = [];
  for (const e of store.D.edgesIn(n)) paintEdge(e, n, r, a, s, root ? null : r, names);
  if (names.length) paintNames(names, n, a, s, root ? null : r);
  for (const q of n.kids) paint(q, a, s);
  if (!n.kids.length && !n.code && (r.w > 300 || root) && !typing.open) {
    g.globalAlpha = a * (root ? 1 : smooth((r.w - 300) / 200));
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    font(clamp(r.w * 0.022, 13, 18));
    g.fillStyle = s.dim;
    g.fillText(
      store.readOnly
        ? 'Nothing in here.'
        : root
          ? 'Drag a shape in, or press B and draw a box.'
          : 'Empty so far. Draw in here, or drag a shape in.',
      r.x + r.w / 2,
      r.y + r.h * 0.55,
    );
    g.textAlign = 'left';
  }
}

function code(n: Box, r: Rect, head: number, alpha: number) {
  g.globalAlpha = alpha;
  const lines = n.code.split('\n'),
    long = Math.max(...lines.map((l) => l.length), 24),
    pad = 0.03 * r.w,
    top = r.y + head * 1.05;
  const bw = r.w - 2 * pad,
    bh = r.h - head * 1.05 - pad * 0.7;
  if (bh <= 8) return;
  box(g, r.x + pad, top, bw, bh, 8);
  g.fillStyle = P.code;
  g.fill();
  const px = Math.min((bw * 0.94) / (long * 0.602), (bh * 0.9) / (lines.length * 1.5), r.w * 0.03);
  if (px <= 3) return;
  font(px, 400, true);
  g.fillStyle = P.codeInk;
  g.textBaseline = 'middle';
  const y0 = top + (bh - lines.length * px * 1.5) / 2;
  lines.forEach((l, i) => {
    const y = y0 + (i + 0.5) * px * 1.5;
    if (y > -px && y < view.H + px) g.fillText(l, r.x + pad + bw * 0.03, y);
  });
}

/** One line: name on the left, type on the right. */
function rowLabel(n: Box, r: Rect, s: Look, o: number, head: number, alpha: number) {
  const px = Math.min(lerp(Math.min(r.h * 0.42, r.w * 0.045), clamp(head * 0.55, 12, 26), o), 26),
    y = lerp(r.y + r.h / 2, r.y + head * 0.62, o);
  if (px < 3.5) return;
  g.textBaseline = 'middle';
  g.globalAlpha = alpha;
  font(px, 600, true);
  g.fillStyle = s.ink;
  g.fillText(cut(n.name, r.w * (n.desc ? 0.58 : 0.94)), r.x + r.w * 0.025, y);
  if (!n.desc) return;
  font(px * 0.9, 400, true);
  g.fillStyle = s.dim;
  g.textAlign = 'right';
  g.fillText(cut(n.desc, r.w * 0.36), r.x + r.w * 0.975, y);
  g.textAlign = 'left';
}

/** Name, icon and description. o goes from 0 (closed, in the middle of the box) to 1 (open, a title along the top). */
function label(n: Box, r: Rect, s: Look, o: number, head: number, alpha: number, host: Look) {
  const c = 1 - o,
    sh = n.shape,
    bare = sh === 'icon',
    pic = !!(n.img || n.icon),
    center = bare || (!!sh && sh !== 'cylinder');
  g.textBaseline = 'middle';
  const ink = bare && o < 0.5 ? host.ink : s.ink,
    dim = bare && o < 0.5 ? host.dim : s.dim;
  const px0 = clamp(Math.min(r.w * 0.095, r.h * 0.15), 0, 26),
    px1 = n.kind === 'table' || n.kind === 'class' ? clamp(head * 0.6, 10, 30) : clamp(head * 0.42, 13, 30);
  let px = lerp(bare ? clamp(Math.min(r.w * 0.13, r.h * 0.14), 0, 20) : px0, px1, o);
  if (px <= 3) {
    if (bare && c > 0 && r.w > 6) {
      g.globalAlpha = alpha * c;
      mark(n, r.x + r.w * 0.2, r.y + r.h * 0.1, r.w * 0.6, r.h * 0.6, ink);
    }
    return;
  }
  g.globalAlpha = alpha;
  font(px, 700);
  const max = r.w * (sh === 'diamond' ? 0.66 : 0.88);
  let tw = g.measureText(n.name).width;
  if (tw > max) {
    px *= max / tw;
    font(px, 700);
    tw = max;
  }
  const at = bare
    ? 0.86
    : center
      ? pic
        ? 0.56
        : n.desc
          ? 0.42
          : 0.5
      : n.kind === 'step'
        ? 0.36
        : pic
          ? 0.45
          : sh === 'cylinder'
            ? 0.36
            : 0.3;
  const y0 = r.y + r.h * at,
    x = lerp(center ? r.x + (r.w - tw) / 2 : r.x + r.w * 0.07, r.x + r.w * 0.028, o),
    y = lerp(y0, r.y + head * 0.6, o);
  g.fillStyle = ink;
  g.fillText(n.name, x, y);
  if (c > 0.02) {
    g.globalAlpha = alpha * c;
    if (pic && bare) mark(n, r.x + r.w * 0.15, r.y + r.h * 0.06, r.w * 0.7, r.h * 0.66, ink);
    else if (pic) {
      const m = Math.min(r.h * 0.24, r.w * 0.2);
      if (sh === 'cylinder') mark(n, r.x + r.w * 0.93 - m, r.y + r.h * 0.24, m, m, ink);
      else mark(n, center ? r.x + (r.w - m) / 2 : r.x + r.w * 0.07, r.y + r.h * (center ? 0.2 : 0.11), m, m, ink);
    }
    const d = px0 * 0.64;
    if (d > 4 && !bare) {
      font(d);
      g.fillStyle = dim;
      if (center) g.textAlign = 'center';
      wrap(n.desc, r.w * (sh === 'diamond' ? 0.5 : 0.86), n.kind === 'step' || center || pic ? 2 : 3).forEach((l, i) =>
        g.fillText(l, center ? r.x + r.w / 2 : r.x + r.w * 0.07, y0 + px0 * (1.15 + i * 0.82)),
      );
      g.textAlign = 'left';
      const inside = !center && n.kind !== 'step' && contents(n);
      if (inside) g.fillText(inside, r.x + r.w * 0.07, r.y + r.h * 0.87);
    }
  }
  if (o > 0.02 && n.desc) {
    g.globalAlpha = alpha * o;
    font(px1 * 0.66);
    g.fillStyle = s.dim;
    const spare = r.w * 0.94 - tw - px1 * 1.2;
    if (spare > 70) g.fillText(cut(n.desc, spare), x + tw + px1 * 0.8, y + px1 * 0.08);
  }
}
/** Such as "4 components inside". */
function contents(n: Box) {
  const count: Partial<Record<Box['kind'], number>> = {};
  for (const q of n.kids) if (!isLeaf(q.kind)) count[q.kind] = (count[q.kind] ?? 0) + 1;
  const top = (Object.entries(count) as [Box['kind'], number][]).sort((a, b) => b[1] - a[1])[0];
  return top ? `${top[1]} ${plural(KINDS[top[0]].toLowerCase(), top[1])} inside` : '';
}

function leaf(n: Box, r: Rect, host: Look) {
  const k = r.w / n.w;
  if (n.kind === 'ink') {
    if (r.w > 4e6) return;
    const p = n.pts!,
      s = r.w / UNIT,
      X = (i: number) => r.x + p[i] * s,
      Y = (i: number) => r.y + p[i + 1] * s;
    g.strokeStyle = n.color ? P.pen[n.color] : host.ink;
    g.lineWidth = Math.max(0.6, n.sw! * k);
    g.lineCap = g.lineJoin = 'round';
    g.beginPath();
    g.moveTo(X(0), Y(0));
    for (let i = 2; i < p.length - 2; i += 2)
      g.quadraticCurveTo(X(i), Y(i), (X(i) + X(i + 2)) / 2, (Y(i) + Y(i + 2)) / 2);
    g.lineTo(X(p.length - 2), Y(p.length - 2));
    g.stroke();
    return;
  }
  g.textBaseline = 'middle';
  if (n.kind === 'text') {
    const px = n.fs! * k;
    if (px < 2.5 || px > 4000 || typing.n === n) return;
    font(px, 500);
    g.fillStyle = n.color ? P.pen[n.color] : host.ink;
    n.name.split('\n').forEach((l, i) => g.fillText(l, r.x, r.y + (i + 0.5) * px * 1.3));
    return;
  }
  const s = look(n);
  const a = g.globalAlpha;
  g.fillStyle = '#000';
  g.globalAlpha = a * 0.13;
  box(g, r.x + 2, r.y + 3, r.w, r.h, 3);
  g.fill();
  g.globalAlpha = a;
  g.fillStyle = s.fill;
  box(g, r.x, r.y, r.w, r.h, 3);
  g.fill();
  let px = r.w * 0.095;
  if (px < 3 || typing.n === n) return;
  let lines: string[] = [];
  for (let i = 0; i < 8; i++) {
    font(px, 500);
    lines = wrap(n.name, r.w * 0.86, 60);
    if (lines.length * px * 1.3 < r.h * 0.88) break;
    px *= 0.85;
  }
  g.fillStyle = s.ink;
  lines.forEach((l, i) => g.fillText(l, r.x + r.w * 0.07, r.y + r.h * 0.07 + (i + 0.5) * px * 1.3));
}

// ---------- arrows ----------
interface Path {
  pts: Pt[];
  top: Box;
  wide: number;
  labelled: boolean;
  /** Where its label is. */
  spot?: Rect;
}
let routes = new Map<Edge, Path | null>();
let walls = new Map<Box, [Box, Rect][]>();
let plain = new Map<Box, [Edge, Pt[]][]>();

/** Boxes an arrow should go around: the solid ones beside the two it joins. */
function obstacles(top: Box, a: Box, b: Box): Rect[] {
  let list = walls.get(top);
  if (!list) {
    const solid = top.kids.filter((k) => !isLeaf(k.kind) && k.kind !== 'group');
    walls.set(top, (list = solid.length > 60 ? [] : solid.map((k) => [k, rect(k)])));
  }
  const { D } = store;
  return list.filter(([k]) => !D.inside(a, k) && !D.inside(b, k)).map(([, r]) => r);
}
/** The plain paths of the arrows on a level, for detours to keep clear of. */
function neighbours(top: Box): [Edge, Pt[]][] {
  let list = plain.get(top);
  if (!list) {
    list = [];
    const all = store.D.edgesIn(top);
    if (all.length <= 80)
      for (const e of all) {
        const [a, b] = store.D.ends(e),
          A = store.D.shared(a, b) === top && anchor(a, top),
          B = A && anchor(b, top),
          p = A && B && (steered(e, top, A, B, []) ?? route(A, B));
        if (p) list.push([e, p]);
      }
    plain.set(top, list);
  }
  return list;
}
/** Points of an arrow on screen. */
export function viaOf(e: Edge, top = store.D.shared(...store.D.ends(e))): Pt[] {
  const s = space(top);
  return (e.via ?? []).map(([x, y]) => [s.x + x * s.k, s.y + y * s.k]);
}
/** The path of an arrow that was given points to pass, or null for one that finds its own way. */
const steered = (e: Edge, top: Box, A: Anchor, B: Anchor, boxes: Rect[]) =>
  e.via ? steer(A, B, viaOf(e, top), boxes, rect(top).w * 0.026) : null;
/** The path of an arrow as it was last drawn, and the place of its label. */
export const drawn = (e: Edge): { pts: Pt[]; spot?: Rect } | null => routes.get(e) ?? null;
/** How far apart arrows that share a way are drawn. It grows as you zoom in, up to room for a label on each. */
const LANE = 24;

/** The paths of all the arrows on a level. They are worked out together, so that none hides another. */
function findPaths(top: Box) {
  const wide = rect(top).w,
    M = 4000,
    edges: Edge[] = [],
    strands: Strand[] = [];
  for (const e of store.D.edgesIn(top)) {
    const [a, b] = store.D.ends(e);
    if (store.D.shared(a, b) !== top) continue;
    const A = anchor(a, top),
      B = anchor(b, top),
      around = obstacles(top, a, b),
      own = steered(e, top, A, B, around),
      pts =
        own ??
        route(A, B, around, wide * 0.026, () =>
          neighbours(top)
            .filter(([o]) => o !== e)
            .map(([, p]) => p),
        );
    if (pts) {
      edges.push(e);
      strands.push({ pts, a: A, b: B, ...(own ? { via: viaOf(e, top) } : {}) });
    } else routes.set(e, null);
  }
  const apart = separate(
    strands,
    (walls.get(top) ?? []).map(([, r]) => r),
    Math.min(wide * 0.011, LANE),
    wide * 1e-5,
  );
  edges.forEach((e, i) =>
    routes.set(e, {
      // Every piece is level or upright, so far-off ends can be pulled in safely.
      pts: apart[i].map(([x, y]): Pt => [clamp(x, -M, view.W + M), clamp(y, -M, view.H + M)]),
      top,
      wide,
      labelled: false,
    }),
  );
}
function findPath(e: Edge): Path | null {
  if (!routes.has(e)) findPaths(store.D.shared(...store.D.ends(e)));
  return routes.get(e) ?? null;
}

/** Draws the end of an arrow at z, coming from y. fill is the background, for hollow shapes. */
function tip(kind: End, z: Pt, y: Pt, size: number, color: string, fill: string) {
  if (kind === 'none') return;
  const a = Math.atan2(z[1] - y[1], z[0] - y[0]),
    cos = Math.cos(a),
    sin = Math.sin(a);
  /** A point so far back along the line, and so far to one side. */
  const at = (back: number, side: number): Pt => [
    z[0] - back * size * cos - side * size * sin,
    z[1] - back * size * sin + side * size * cos,
  ];
  const path = (...pts: Pt[]) => {
    g.beginPath();
    pts.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p)));
  };
  const hollow = () => {
    g.closePath();
    g.fillStyle = fill;
    g.fill();
    g.stroke();
    g.fillStyle = color;
  };
  switch (kind) {
    case 'arrow':
      path(z, at(10, 4.4), at(10, -4.4));
      g.closePath();
      g.fill();
      return;
    case 'open':
      path(at(9, 5), z, at(9, -5));
      g.stroke();
      return;
    case 'triangle':
      path(z, at(13, 7), at(13, -7));
      return hollow();
    case 'diamond':
      path(z, at(9, 5), at(18, 0), at(9, -5));
      g.closePath();
      g.fill();
      return;
  }
  // Crow's foot: what is nearest the box says "one" or "many", the mark behind it says whether there can be none.
  if (kind === 'many' || kind === 'zero-many') {
    path(at(0, 6), at(11, 0), at(0, -6));
    g.stroke();
  } else {
    path(at(6, 6), at(6, -6));
    g.stroke();
  }
  if (kind === 'zero-one' || kind === 'zero-many') {
    g.beginPath();
    g.ellipse(...at(15, 0), 3.8 * size, 3.8 * size, 0, 0, 2 * Math.PI);
    hollow();
  } else {
    const b = kind === 'one' ? 10 : 14;
    path(at(b, 6), at(b, -6));
    g.stroke();
  }
}

function paintEdge(e: Edge, n: Box, T: Rect, alpha: number, s: Look, clip: Rect | null, names: Name[]) {
  if (alpha < 0.02) return;
  const R = findPath(e);
  if (!R) return;
  const { pts, top } = R,
    { W, H } = view,
    xs = pts.map((p) => p[0]),
    ys = pts.map((p) => p[1]);
  if (Math.max(...xs) < 0 || Math.min(...xs) > W || Math.max(...ys) < 0 || Math.min(...ys) > H) return;
  const way = wayOf(store.D, e, chosen),
    on = store.edge === e || !!way;
  const note = noteOnEdge(e),
    hot = s.dark ? P.dark : P;
  const color = note
      ? P.pen[MARK[note][0]]
      : on
        ? way === 'in' && store.edge !== e
          ? hot.inward
          : hot.hot
        : e.color
          ? P.pen[e.color]
          : s.ink,
    size = clamp((n === top ? T.w : R.wide) / 900, 0.25, 1);
  const clipped = n !== top && clip;
  if (clipped) {
    g.save();
    box(g, clip.x, clip.y, clip.w, clip.h, 0);
    g.clip();
  }
  g.globalAlpha = alpha;
  g.strokeStyle = g.fillStyle = color;
  g.lineWidth = (on || note ? 2.5 : 1.6) * size;
  g.lineCap = 'butt';
  if (note === 'delete') g.globalAlpha = alpha * 0.55;
  if (e.dash || note === 'delete') g.setLineDash([7 * size, 5 * size]);
  g.beginPath();
  g.moveTo(...pts[0]);
  const half = (p: Pt, q: Pt) => Math.hypot(p[0] - q[0], p[1] - q[1]) / 2;
  for (let i = 1; i < pts.length - 1; i++)
    g.arcTo(...pts[i], ...pts[i + 1], Math.min(10 * size, half(pts[i], pts[i + 1]), half(pts[i], pts[i - 1])));
  g.lineTo(...pts[pts.length - 1]);
  g.stroke();
  g.setLineDash([]);
  const { tail, head } = endsOf(e);
  tip(head, pts[pts.length - 1], pts[pts.length - 2], size, color, s.fill);
  tip(tail, pts[0], pts[1], size, color, s.fill);
  const seen: [Pt, Pt][] = [];
  for (let i = 1; i < pts.length; i++) {
    const p = pts[i - 1],
      q = pts[i];
    if (Math.max(p[0], q[0]) < 0 || Math.min(p[0], q[0]) > W || Math.max(p[1], q[1]) < 0 || Math.min(p[1], q[1]) > H)
      continue;
    if (n === top || !R.labelled) edgeHits.push([e, p, q]);
    lines.push([e, p, q]);
    seen.push([p, q]);
  }
  if (e.label && seen.length && !R.labelled) {
    // Labels of arrows that join something deeper inside the selection still wait for room.
    const must = store.edge === e || store.S.some((q) => q.id === e.from || q.id === e.to);
    names.push({ e, R, seen, color, on, must });
  }
  if (clipped) g.restore();
}

/** An arrow whose label still needs a place, and the pieces of it on screen. */
interface Name {
  e: Edge;
  R: Path;
  seen: [Pt, Pt][];
  color: string;
  on: boolean;
  /** Shown even where there is no clear place for it. */
  must: boolean;
}
interface Spot extends Rect {
  /** Reads from bottom to top. */
  up: boolean;
  /** The part of the line to blank out behind the text, if any. */
  back: Rect | null;
}
/** The arrow pieces on screen, and the places taken by labels, in this frame. */
let lines: [Edge, Pt, Pt][] = [];
let taken: Rect[] = [];
/** The selected boxes, in this frame. */
let chosen: ReadonlySet<Box> = new Set();
const touch = (a: Rect, b: Rect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Labels go on after all the arrows of a box, so that no arrow runs through the text of another. */
function paintNames(names: Name[], n: Box, alpha: number, s: Look, clip: Rect | null) {
  const boxes = n.kids.filter((k) => !isLeaf(k.kind) && k.kind !== 'group').map(rect);
  const near = boxes.filter((r) => r.x < view.W && r.y < view.H && r.x + r.w > 0 && r.y + r.h > 0);
  // What is selected gets the first pick.
  for (const { e, R, seen, color, must } of [...names].sort((a, b) => +b.must - +a.must || +b.on - +a.on)) {
    const px = clamp(R.wide * 0.0135, 0, 14),
      cut = n !== R.top && clip;
    if (px <= 6) continue;
    font(px, 500);
    const spot = place(e, seen, g.measureText(e.label!).width + px * 0.9, px, near, cut || null, must);
    if (!spot) continue;
    R.labelled = true;
    R.spot = spot;
    taken.push(spot);
    g.globalAlpha = alpha;
    if (cut) {
      g.save();
      box(g, cut.x, cut.y, cut.w, cut.h, 0);
      g.clip();
    }
    if (spot.back) {
      g.fillStyle = s.fill;
      g.beginPath();
      g.roundRect(spot.back.x, spot.back.y, spot.back.w, spot.back.h, 4);
      g.fill();
    }
    g.fillStyle = color;
    g.textBaseline = 'middle';
    const x = spot.x + spot.w / 2,
      y = spot.y + spot.h / 2;
    if (spot.up) g.fillTextUp(e.label!, x, y);
    else {
      g.textAlign = 'center';
      g.fillText(e.label!, x, y);
      g.textAlign = 'left';
    }
    if (cut) g.restore();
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
  const { W, H } = view,
    h = px * 1.15;
  const L = Math.max(view.inset, clip?.x ?? -Infinity),
    R = Math.min(W, clip ? clip.x + clip.w : Infinity),
    T = Math.max(60, clip?.y ?? -Infinity),
    B = Math.min(H - 70, clip ? clip.y + clip.h : Infinity);
  const pieces = seen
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
  for (const { x, y, len, flat } of pieces) {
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
        for (const [o, p, q] of lines) {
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
  const { x, y, len, flat } = pieces[0];
  return at(x, y, false, flat, len);
}

// ---------- whole pictures ----------
export function paintScene(surface: Surface) {
  g = surface;
  routes = new Map();
  walls = new Map();
  plain = new Map();
  edgeHits.length = 0;
  lines = [];
  taken = [];
  chosen = new Set(store.S);
  badges = [];
  shown = 0;
  g.globalAlpha = 1;
  let start = view.cam.f;
  while (up(start) && !(covers(rect(start)) && openness(start) === 1)) start = up(start)!;
  g.fillStyle = P.bg;
  g.fillRect(0, 0, view.W, view.H);
  g.textAlign = 'left';
  let base = start;
  while (base.kind === 'group') base = up(base)!;
  if (!isRoot(base)) {
    g.fillStyle = look(base).fill;
    g.fillRect(0, 0, view.W, view.H);
  }
  paint(start, 1, look(start));
  paintBadges();
  g.globalAlpha = 1;
}
export function useCanvas(c: HTMLCanvasElement) {
  paper = document.createElement('canvas').getContext('2d')!;
  return onCanvas(c.getContext('2d')!);
}
/** The current view without selection marks. */
function clean(draw: () => void) {
  const { S, edge } = store,
    inset = view.inset;
  store.S = [];
  store.edge = null;
  view.inset = 0;
  try {
    draw();
  } finally {
    store.S = S;
    store.edge = edge;
    view.inset = inset;
    view.draw();
  }
}
export function toPng(scale = 2): Promise<Blob> {
  const c = document.createElement('canvas');
  c.width = view.W * scale;
  c.height = view.H * scale;
  const ctx = c.getContext('2d')!;
  ctx.scale(scale, scale);
  clean(() => paintScene(onCanvas(ctx)));
  return new Promise((ok, no) =>
    c.toBlob((b) => (b ? ok(b) : no(new Error('The picture could not be made.'))), 'image/png'),
  );
}
export function toSvg(style: string): string {
  const s = new SvgSurface(Math.round(view.W), Math.round(view.H), paper);
  clean(() => paintScene(s));
  return s.toString(style);
}
export { space };

/** One box, framed, as a PNG data address. The person's own view is left as it was. */
export async function pictureOf(
  D: typeof store.D,
  n: Box,
  marks: Map<string, Mark> | null,
  w = 1200,
  h = 800,
): Promise<string> {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const ctx = c.getContext('2d')!;
  const draw = () => {
    const was = { ...view },
      shownD = store.D,
      shownMarks = suggested.marks;
    clean(() => {
      try {
        store.D = D;
        suggested.marks = marks;
        view.W = w;
        view.H = h;
        view.inset = view.foot = 0;
        view.cam = frame(n);
        rebase();
        paintScene(onCanvas(ctx));
      } finally {
        store.D = shownD;
        suggested.marks = shownMarks;
        view.W = was.W;
        view.H = was.H;
        view.cam = was.cam;
        view.foot = was.foot;
        forget();
      }
    });
  };
  draw();
  if (Object.keys(D.assets).length) {
    await new Promise((r) => setTimeout(r, 150)); // imported icons load the first time they are drawn
    draw();
  }
  return c.toDataURL('image/png');
}
