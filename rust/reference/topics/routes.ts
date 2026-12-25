import { crossings, direct, route, type Anchor, type Pt, type Rect } from '../../../src/routes';
import { SHAPES } from '../lib/gen';
import { Rng, write } from '../lib/common';

const r = new Rng('routes');
/** Every third case is on a coarse grid, where ties and exact touching happen. */
const snap = (v: number, grid: number) => (grid ? Math.round(v / grid) * grid : v);
const rect = (grid: number, span = 600): Rect => ({
  x: snap(r.num(0, span), grid),
  y: snap(r.num(0, span * 0.7), grid),
  w: Math.max(grid || 8, snap(r.num(20, 180), grid)),
  h: Math.max(grid || 8, snap(r.num(14, 140), grid)),
});
const anchor = (grid: number, kind: string): Anchor => {
  const a: Anchor = rect(grid);
  if (kind === 'mid') a.mid = true;
  if (kind === 'shape') {
    a.mid = true;
    a.shape = r.pick(SHAPES);
  }
  if (kind === 'flat') a.flat = true;
  return a;
};
const KINDS = ['plain', 'plain', 'plain', 'plain', 'mid', 'shape', 'flat'];

/** Puts B where it is in an awkward relation to A. */
function relate(A: Anchor, B: Anchor, how: number) {
  switch (how) {
    case 0: // level
      B.x = A.x + A.w + r.int(0, 3) * 20;
      B.y = A.y;
      B.h = A.h;
      break;
    case 1: // stacked
      B.y = A.y + A.h + r.int(0, 3) * 20;
      B.x = A.x;
      B.w = A.w;
      break;
    case 2: // overlapping
      B.x = A.x + A.w * r.num(-0.5, 0.5);
      B.y = A.y + A.h * r.num(-0.5, 0.5);
      break;
    case 3: // nearly level, sharing only a little height
      B.x = A.x + A.w + r.num(1, 100);
      B.y = A.y + A.h * r.num(0.7, 0.95);
      break;
    case 4: // corner to corner, close
      B.x = A.x + A.w + r.num(0, A.w * 0.2);
      B.y = A.y + A.h + r.num(0, 60);
      break;
  }
}

const cases: unknown[] = [];
for (let i = 0; i < 520; i++) {
  const grid = i % 3 === 0 ? 20 : 0,
    ka = r.pick(KINDS),
    kb = r.pick(KINDS),
    A = anchor(grid, ka),
    B = anchor(grid, kb);
  if (r.chance(0.3)) relate(A, B, r.int(0, 4));
  const boxes: Rect[] = [];
  const count = i < 100 ? 0 : r.int(1, i % 7 === 0 ? 20 : 7);
  for (let k = 0; k < count; k++) {
    const q = rect(grid);
    if (r.chance(0.5)) {
      // In the way: between the two.
      q.x = snap((A.x + B.x) / 2 + r.num(-60, 60), grid);
      q.y = snap((A.y + B.y) / 2 + r.num(-60, 60), grid);
    }
    boxes.push(q);
  }
  const gap = i % 2 ? 12 : Math.round(r.num(2, 40) * 100) / 100;
  let others: Pt[][] | null = null;
  if (i % 4 === 1 || i % 4 === 2) {
    others = [];
    for (let k = r.int(1, 8); k > 0; k--) {
      const p = direct(rect(grid), rect(grid));
      if (p) others.push(p);
    }
  }
  let asked = 0;
  const plain = direct(A, B);
  const path = route(A, B, boxes, gap, others ? () => (asked++, others!) : undefined);
  cases.push({
    name: `${i}-${ka}-${kb}-${count}`,
    a: A,
    b: B,
    boxes,
    gap,
    others,
    direct: plain,
    route: path,
    othersAsked: asked > 0,
    crossingsDirect: plain ? crossings(plain, boxes) : null,
    crossingsRoute: path ? crossings(path, boxes) : null,
  });
}
// The defaults: no obstacles given, gap 12.
for (let i = 0; i < 20; i++) {
  const A = anchor(i % 2 ? 20 : 0, 'plain'),
    B = anchor(i % 2 ? 20 : 0, 'plain');
  cases.push({
    name: `${520 + i}-defaults`,
    a: A,
    b: B,
    boxes: null,
    gap: null,
    others: null,
    direct: direct(A, B),
    route: route(A, B),
    othersAsked: false,
    crossingsDirect: null,
    crossingsRoute: null,
  });
}

const only: unknown[] = [];
for (let i = 0; i < 80; i++) {
  const grid = i % 2 ? 20 : 0,
    pts: Pt[] = [[snap(r.num(0, 600), grid), snap(r.num(0, 400), grid)]];
  for (let k = r.int(1, 7); k > 0; k--) {
    const [x, y] = pts[pts.length - 1];
    pts.push(k % 2 ? [snap(r.num(0, 600), grid), y] : [x, snap(r.num(0, 400), grid)]);
  }
  const boxes = Array.from({ length: r.int(1, 14) }, () => rect(grid));
  only.push({ name: `c${i}`, pts, boxes, n: crossings(pts, boxes) });
}
write('routes.json', { crossings: only }, cases);
