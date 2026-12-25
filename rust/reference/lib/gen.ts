// Made-up diagrams. Every id is a letter and a number, so that no object in JavaScript puts them in another order.
import { isLeaf, isRow } from '../../../src/kinds';
import { COLORS } from '../../../src/library';
import {
  UNIT,
  interiorH,
  type Box,
  type DiagramData,
  type Edge,
  type End,
  type Kind,
  type Shape,
} from '../../../src/model';
import type { Rng } from './common';

export const SHAPES: Shape[] = ['pill', 'ellipse', 'diamond', 'hexagon', 'slant', 'cylinder', 'icon'];
export const ENDS: End[] = ['none', 'arrow', 'open', 'triangle', 'diamond', 'one', 'zero-one', 'many', 'zero-many'];
export const WORDS =
  'orders billing auth cache queue worker ledger search gateway report mailer index store sync audit quota session basket catalog payments'.split(
    ' ',
  );
export const LABELS = [
  'reads',
  'writes',
  'calls',
  'publishes',
  'sends events to',
  'charges',
  '',
  '',
  'asks',
  'is a',
  'has many',
];

export const box = (
  id: string,
  kind: Kind,
  name: string,
  x: number,
  y: number,
  w: number,
  h: number,
  more: Partial<Box> = {},
): Box => ({
  id,
  kind,
  name,
  desc: '',
  code: '',
  x,
  y,
  w,
  h,
  kids: [],
  ...more,
});
export const rootOf = (kids: Box[], name = 'System', more: Partial<Box> = {}): Box =>
  box('root', 'system', name, 0, 0, 1000, 780, { kids, ...more });

const KIND_IN: Partial<Record<Kind, Kind[]>> = {
  system: ['service', 'app', 'database', 'queue', 'external', 'actor', 'group', 'component'],
  service: ['component', 'component', 'queue', 'database'],
  app: ['component'],
  component: ['class', 'component', 'step', 'state'],
  class: ['field', 'method'],
  database: ['table'],
  table: ['column'],
  group: ['service', 'component'],
};

export interface Gen {
  /** Deepest level of boxes. */
  depth?: number;
  /** Most boxes in one box. */
  most?: number;
  /** Arrows for each box. */
  arrows?: number;
  via?: boolean;
  notes?: boolean;
  colors?: boolean;
}

/** A diagram with boxes in a loose grid, sometimes overlapping, nested to a few levels. */
export function random(r: Rng, o: Gen = {}): DiagramData {
  const { depth = 2, most = 5, arrows = 0.6, via = false, notes = true, colors = true } = o;
  let n = 0;
  const all: Box[] = [];
  const fill = (p: Box, level: number) => {
    const count = r.int(level === 0 ? 2 : 0, most),
      H = interiorH(p),
      rows = p.kind === 'class' || p.kind === 'table',
      cols = rows ? 1 : Math.max(1, Math.ceil(Math.sqrt(count))),
      lines = Math.max(1, Math.ceil(count / cols));
    for (let i = 0; i < count; i++) {
      const kind = r.pick(KIND_IN[p.kind] ?? ['component']),
        cw = 920 / cols,
        ch = Math.max(30, (H - 110) / lines),
        w = isRow(kind) ? 920 : cw * r.num(0.45, 0.85),
        h = isRow(kind) ? Math.min(90, ch * 0.8) : Math.max(20, Math.min(ch * r.num(0.5, 0.85), w * r.num(0.55, 0.9)));
      const x = isRow(kind) ? 40 : 40 + (i % cols) * cw + r.num(0, cw - w),
        y = 85 + Math.floor(i / cols) * ch + r.num(0, Math.max(0, ch - h));
      const q = box('b' + ++n, kind, `${r.pick(WORDS)} ${n}`, x, y, w, h);
      if (r.chance(0.4)) q.desc = `${r.pick(WORDS)} ${r.pick(WORDS)}`;
      if (!isRow(kind) && kind !== 'group' && r.chance(0.2)) q.shape = r.pick(SHAPES);
      if (colors && r.chance(0.15)) q.color = r.pick(Object.keys(COLORS));
      p.kids.push(q);
      all.push(q);
      if (level < depth && r.chance(0.6)) fill(q, level + 1);
    }
    if (notes && !rows && r.chance(0.25)) {
      const w = r.num(60, 200);
      const q = box(
        'n' + ++n,
        r.pick(['note', 'text'] as Kind[]),
        'remember the ' + r.pick(WORDS),
        r.num(0, 1000 - w),
        r.num(0, H * 0.8),
        w,
        w * 0.5,
      );
      if (q.kind === 'text') q.fs = r.num(12, 30);
      p.kids.push(q);
    }
  };
  const root = rootOf([]);
  fill(root, 0);
  const edges = randomEdges(r, root, Math.round(all.length * arrows), via);
  return { root, edges };
}

/** Arrows between boxes where neither holds the other, mostly between neighbours. */
export function randomEdges(r: Rng, root: Box, count: number, via = false, from = 0): Edge[] {
  const all: { n: Box; path: Box[] }[] = [];
  const walk = (n: Box, path: Box[]) => {
    for (const k of n.kids) {
      if (!isLeaf(k.kind)) all.push({ n: k, path: [...path, k] });
      walk(k, [...path, k]);
    }
  };
  walk(root, [root]);
  const edges: Edge[] = [];
  for (let tries = 0; edges.length < count && tries < count * 8; tries++) {
    const a = r.pick(all),
      near = all.filter((b) => b.path[b.path.length - 2] === a.path[a.path.length - 2]),
      b = r.chance(0.7) && near.length > 1 ? r.pick(near) : r.pick(all);
    if (!a || !b || a.path.includes(b.n) || b.path.includes(a.n)) continue;
    const e: Edge = { id: 'e' + (from + edges.length + 1), from: a.n.id, to: b.n.id, label: r.pick(LABELS) };
    if (r.chance(0.2)) e.dash = 1;
    if (r.chance(0.25)) {
      e.tail = r.pick(ENDS);
      e.head = r.pick(ENDS);
    } else if (r.chance(0.1)) e.heads = r.pick(['both', 'none'] as const);
    if (r.chance(0.1)) e.color = r.pick(Object.keys(COLORS));
    if (via && r.chance(0.35)) {
      let i = 0;
      while (a.path[i] === b.path[i]) i++;
      const top = a.path[i - 1],
        H = top === root ? 780 : (UNIT * top.h) / top.w;
      e.via = Array.from({ length: r.int(1, 3) }, (): [number, number] => [
        Math.round(r.num(0, 1000)),
        Math.round(r.num(0, H)),
      ]);
    }
    edges.push(e);
  }
  return edges;
}

export const boxes = (root: Box): Box[] => [root, ...root.kids.flatMap(boxes)];
