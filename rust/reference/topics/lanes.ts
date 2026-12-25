import { separate, type Strand } from '../../../src/lanes';
import { direct, route, type Anchor, type Pt, type Rect } from '../../../src/routes';
import { steer } from '../../../src/steer';
import { Rng, write } from '../lib/common';
import { SHAPES } from '../lib/gen';

const r = new Rng('lanes');
const cases: unknown[] = [];

for (let i = 0; cases.length < 320; i++) {
  // A level of boxes in a grid, with arrows between them, routed as paint.ts routes them.
  const wide = r.pick([400, 1000, 1280, 2400, 9000]),
    k = wide / 1000,
    cols = r.int(2, 5),
    rows = r.int(1, 4),
    regular = r.chance(0.6),
    want = i < 40 ? 1 + (i % 40) : r.int(2, r.chance(0.3) ? 40 : 14);
  const slots: Rect[] = [];
  for (let y = 0; y < rows; y++)
    for (let x = 0; x < cols; x++) {
      if (r.chance(0.15)) continue;
      const cw = 1000 / cols,
        ch = 700 / rows,
        w = cw * (regular ? 0.6 : r.num(0.3, 0.8)),
        h = ch * (regular ? 0.55 : r.num(0.3, 0.75));
      slots.push({
        x: k * (x * cw + (regular ? (cw - w) / 2 : r.num(0, cw - w))),
        y: k * (y * ch + (regular ? (ch - h) / 2 : r.num(0, ch - h))),
        w: k * w,
        h: k * h,
      });
    }
  if (slots.length < 2) continue;
  const round = r.chance(0.35),
    flat = !round && r.chance(0.12);
  const anchors = slots.map((s): Anchor => {
    const a: Anchor = { ...s };
    if (flat) a.flat = true;
    else if (round && r.chance(0.8))
      Object.assign(a, { mid: true, shape: r.pick(SHAPES.filter((q) => q !== 'cylinder')) });
    else if (r.chance(0.08)) a.mid = true;
    return a;
  });
  // A few boxes take most of the arrows, so that they share ways.
  const hubs = r.some(
    anchors.map((_, j) => j),
    Math.min(3, anchors.length),
  );
  const strands: Strand[] = [];
  const gap = wide * 0.026;
  for (let tries = 0; strands.length < want && tries < want * 6; tries++) {
    const p = r.chance(0.6) ? r.pick(hubs) : r.int(0, anchors.length - 1),
      q = r.int(0, anchors.length - 1);
    if (p === q) continue;
    const a = anchors[p],
      b = anchors[q],
      others = slots.filter((_, j) => j !== p && j !== q);
    let pts: Pt[] | null = null,
      via: Pt[] | undefined;
    if (r.chance(0.12)) {
      const shared: Pt = [k * (r.int(1, 9) * 100), k * (r.int(1, 6) * 100)];
      via = r.chance(0.5) ? [shared] : [[k * r.num(0, 1000), k * r.num(0, 700)]];
      pts = steer(a, b, via, others, gap);
      if (!pts) via = undefined;
    }
    pts ??= r.chance(0.15) ? direct(a, b) : route(a, b, others, gap);
    if (pts) strands.push({ pts, a, b, ...(via ? { via } : {}) });
  }
  if (!strands.length) continue;
  const g = i % 9 === 0 ? r.num(2, 60) : Math.min(wide * 0.011, 24),
    eps = wide * 1e-5;
  const walls = r.chance(0.1) ? [] : slots;
  cases.push({
    name: `${cases.length}-${strands.length}s${round ? '-round' : ''}${flat ? '-flat' : ''}`,
    strands,
    walls,
    gap: g,
    eps,
    out: separate(strands, walls, g, eps),
  });
}
write('lanes.json', {}, cases);
