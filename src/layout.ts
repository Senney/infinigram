// Automatic layout. Pure: sizes and links in, positions out. Used by Tidy and by the SQL import,
// and it is what will let a model say what goes where without giving coordinates.
import { Graph, layout as dagre } from '@dagrejs/dagre';

export interface Item {
  id: string;
  w: number;
  h: number;
}
export interface Placed {
  at: Map<string, { x: number; y: number }>;
  w: number;
  h: number;
}

function flow(items: Item[], links: [string, string][], dir: 'LR' | 'TB', gap: number): Placed {
  const g = new Graph({ multigraph: false });
  g.setGraph({ rankdir: dir, nodesep: gap * 0.7, ranksep: gap * 1.2, marginx: 0, marginy: 0 });
  g.setDefaultEdgeLabel(() => ({}));
  for (const i of items) g.setNode(i.id, { width: i.w, height: i.h });
  for (const [a, b] of links) if (a !== b && !g.hasEdge(b, a)) g.setEdge(a, b);
  dagre(g);
  const at = new Map<string, { x: number; y: number }>();
  let x0 = Infinity,
    y0 = Infinity,
    x1 = -Infinity,
    y1 = -Infinity;
  for (const i of items) {
    const n = g.node(i.id) as { x: number; y: number };
    const p = { x: n.x - i.w / 2, y: n.y - i.h / 2 };
    at.set(i.id, p);
    x0 = Math.min(x0, p.x);
    y0 = Math.min(y0, p.y);
    x1 = Math.max(x1, p.x + i.w);
    y1 = Math.max(y1, p.y + i.h);
  }
  for (const p of at.values()) {
    p.x -= x0;
    p.y -= y0;
  }
  return { at, w: x1 - x0, h: y1 - y0 };
}

/** Folds a long left-to-right layout into bands that run back and forth, so it fills the space instead of a thin strip. */
function fold(items: Item[], flat: Placed, bands: number, gap: number): Placed | null {
  const middle = (i: Item) => flat.at.get(i.id)!.x + i.w / 2;
  const columns: Item[][] = [];
  for (const i of [...items].sort((a, b) => middle(a) - middle(b))) {
    const last = columns[columns.length - 1];
    if (last && Math.abs(middle(last[0]) - middle(i)) < 1) last.push(i);
    else columns.push([i]);
  }
  if (columns.length < bands * 2) return null;
  const at = new Map<string, { x: number; y: number }>(),
    per = Math.ceil(columns.length / bands);
  const wide = Math.max(...columns.flat().map((i) => i.w)) + gap * 1.2;
  let y = 0;
  for (let b = 0; b < bands; b++) {
    const band = columns.slice(b * per, (b + 1) * per),
      list = band.flat();
    if (!list.length) break;
    const top = Math.min(...list.map((i) => flat.at.get(i.id)!.y)),
      bottom = Math.max(...list.map((i) => flat.at.get(i.id)!.y + i.h));
    band.forEach((col, c) => {
      const slot = b % 2 ? per - 1 - c : c;
      for (const i of col)
        at.set(i.id, { x: slot * wide + (wide - gap * 1.2 - i.w) / 2, y: y + flat.at.get(i.id)!.y - top });
    });
    y += bottom - top + gap * 1.2;
  }
  const left = Math.min(...[...at.values()].map((p) => p.x));
  for (const p of at.values()) p.x -= left;
  return { at, w: Math.max(...items.map((i) => at.get(i.id)!.x + i.w)), h: y - gap * 1.2 };
}

/** Rows of items, filled left to right up to a width. */
function rows(items: Item[], width: number, gap: number): Placed {
  const at = new Map<string, { x: number; y: number }>();
  let x = 0,
    y = 0,
    tall = 0,
    wide = 0;
  for (const i of items) {
    if (x > 0 && x + i.w > width) {
      x = 0;
      y += tall + gap;
      tall = 0;
    }
    at.set(i.id, { x, y });
    x += i.w + gap;
    tall = Math.max(tall, i.h);
    wide = Math.max(wide, x - gap);
  }
  return { at, w: wide, h: y + tall };
}

/** Places linked items in the direction of their arrows, and the rest in rows underneath. aspect is width over height; across keeps the flow left to right. */
export function arrange(items: Item[], links: [string, string][], aspect = 1.4, across = false): Placed {
  if (!items.length) return { at: new Map(), w: 0, h: 0 };
  const gap = (items.reduce((s, i) => s + Math.min(i.w, i.h), 0) / items.length) * 0.45;
  const ids = new Set(items.map((i) => i.id));
  const real = links.filter(([a, b]) => a !== b && ids.has(a) && ids.has(b));
  const linked = new Set(real.flat());
  const joined = items.filter((i) => linked.has(i.id));
  const loose = items.filter((i) => !linked.has(i.id));
  const spare = (w: number, h: number) => Math.max(w, h * aspect); // smaller means it fits the space at a larger size
  const tries: Placed[] = [];
  const area = items.reduce((s, i) => s + (i.w + gap) * (i.h + gap), 0);
  const flows: Placed[] = [];
  if (joined.length) {
    const wide = flow(joined, real, 'LR', gap);
    flows.push(wide);
    if (!across) flows.push(flow(joined, real, 'TB', gap));
    if (wide.w > wide.h * aspect * 1.6)
      for (const n of [2, 3]) {
        const f = fold(joined, wide, n, gap);
        if (f) flows.push(f);
      }
  } else flows.push({ at: new Map(), w: 0, h: 0 });
  for (const top of flows) {
    if (!loose.length) {
      tries.push(top);
      continue;
    }
    const widths = [
      Math.max(top.w, Math.sqrt(area * aspect)),
      Math.sqrt(area * aspect) * 1.3,
      Math.sqrt(area * aspect) * 0.8,
    ];
    for (const width of widths) {
      const under = rows(loose, Math.max(width, top.w), gap);
      const y = joined.length ? top.h + gap * 1.2 : 0;
      const at = new Map(top.at);
      for (const [id, p] of under.at) at.set(id, { x: p.x, y: p.y + y });
      tries.push({ at, w: Math.max(top.w, under.w), h: y + under.h });
    }
  }
  return tries.reduce((a, b) => (spare(b.w, b.h) < spare(a.w, a.h) * 0.9 ? b : a));
}
