import { Diagram } from '../../../src/model';
import type { Anchor, Pt, Rect } from '../../../src/routes';
import { behind, steer } from '../../../src/steer';
import { Rng, clone, write } from '../lib/common';
import { SHAPES, random } from '../lib/gen';

const r = new Rng('steer');
const snap = (v: number, grid: number) => (grid ? Math.round(v / grid) * grid : v);
const rect = (grid: number): Rect => ({
  x: snap(r.num(0, 800), grid),
  y: snap(r.num(0, 560), grid),
  w: Math.max(grid || 8, snap(r.num(30, 180), grid)),
  h: Math.max(grid || 8, snap(r.num(20, 130), grid)),
});
const anchor = (grid: number): Anchor => {
  const a: Anchor = rect(grid),
    k = r.int(0, 9);
  if (k === 0) a.mid = true;
  if (k === 1) Object.assign(a, { mid: true, shape: r.pick(SHAPES) });
  if (k === 2) a.flat = true;
  return a;
};

const cases: unknown[] = [];
for (let i = 0; i < 260; i++) {
  const grid = i % 3 === 0 ? 20 : 0,
    a = anchor(grid),
    b = anchor(grid);
  const inside = (q: Rect): Pt => [q.x + q.w * r.num(0, 1), q.y + q.h * r.num(0, 1)];
  const via: Pt[] = Array.from({ length: r.int(1, i % 5 === 0 ? 6 : 3) }, (): Pt => {
    const k = r.int(0, 11);
    if (k === 0) return inside(a);
    if (k === 1) return inside(b);
    // Level or upright with an end, where a straight piece is possible.
    if (k === 2) return [snap(r.num(0, 900), grid), a.y + a.h / 2];
    if (k === 3) return [b.x + b.w / 2, snap(r.num(0, 650), grid)];
    return [snap(r.num(-50, 900), grid), snap(r.num(-50, 650), grid)];
  });
  // Sometimes only points inside the ends, which leaves nothing.
  if (i % 40 === 0) via.splice(0, via.length, inside(a), inside(b));
  const boxes = Array.from({ length: r.int(0, 8) }, () => rect(grid));
  const gap = i % 2 ? 26 : Math.round(r.num(3, 40) * 100) / 100;
  cases.push({ name: `${i}-${via.length}pt`, a, b, via, boxes, gap, pts: steer(a, b, via, boxes, gap) });
}

const passes: unknown[] = [];
for (let i = 0; i < 40; i++) {
  const data = random(r, { depth: 2, most: 6, arrows: 0.8, via: true, notes: true });
  if (!data.edges!.length) continue;
  const D = new Diagram(clone(data));
  const edges = D.edges.map((e) => [e.id, behind(D, e).map((n) => n.id)]);
  passes.push({ name: `d${i}`, diagram: data, edges });
}
write('steer.json', { behind: passes }, cases);
