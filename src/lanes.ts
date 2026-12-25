// Moves arrows that would lie on top of each other into lanes side by side, like the lines on a transit map.
// It only shifts the level and upright pieces that routes.ts made, so arrows keep their shape.
import type { Anchor, Pt, Rect } from './routes';

/** An arrow's path, and the boxes it joins. */
export interface Strand {
  pts: Pt[];
  a: Anchor;
  b: Anchor;
  /** Points the person chose. The pieces through them keep their place, and others make room. */
  via?: Pt[];
}
/** One straight piece of a path. */
interface Piece {
  /** Which strand, and which piece of it. */
  s: number;
  i: number;
  /** Where it is across its direction: y for level pieces, x for upright ones. */
  c: number;
  /** Where it starts and ends along its direction. */
  from: number;
  to: number;
  /** Where it has been moved to. */
  x: number;
  held: boolean;
}

/** True when the first piece is level. Pieces take turns, so this settles the rest, even ones of no length. */
function startsFlat(pts: Pt[]): boolean {
  for (let i = 1; i < pts.length; i++) {
    const dx = Math.abs(pts[i][0] - pts[i - 1][0]),
      dy = Math.abs(pts[i][1] - pts[i - 1][1]);
    if (dx !== dy) return dx > dy === (i % 2 === 1);
  }
  return true;
}

/**
 * Follows two paths that run together until they part. Returns 1 or -1 for the side of q that p has to be on so they
 * do not cross there, seen in the direction of travel, or 0 if they never part. i and j are the points they are
 * heading for, and di and dj are 1 or -1 for the way along each path.
 */
function parting(p: Pt[], i: number, di: number, q: Pt[], j: number, dj: number, eps: number): number {
  /** Which way a path turns at a point: 1, -1, or 0 at its end. */
  const turn = (t: Pt[], k: number, d: number) => {
    const a = t[k - d],
      b = t[k],
      c = t[k + d];
    return c ? Math.sign((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])) : 0;
  };
  while (p[i] && q[j]) {
    const a = p[i - di],
      b = p[i],
      flat = Math.abs(b[0] - a[0]) > Math.abs(b[1] - a[1]) ? 0 : 1;
    const ahead = (b[flat] - q[j][flat]) * Math.sign(b[flat] - a[flat]);
    const tp = turn(p, i, di),
      tq = turn(q, j, dj);
    if (ahead < -eps) return tp;
    if (ahead > eps) return -tq;
    if (tp !== tq) return tp && tq ? tp : 0;
    if (!tp) return 0;
    i += di;
    j += dj;
  }
  return 0;
}

/** Negative when p should come before q (above it, or left of it) where both lie on the same line. */
function order(strands: Strand[], p: Piece, q: Piece, flat: boolean, eps: number): number {
  if (p.s > q.s) return -order(strands, q, p, flat, eps);
  const P = strands[p.s].pts,
    Q = strands[q.s].pts,
    dir = Math.sign(p.to - p.from),
    same = dir === Math.sign(q.to - q.from);
  const on = parting(P, p.i, 1, Q, same ? q.i : q.i - 1, same ? 1 : -1, eps),
    back = -parting(P, p.i - 1, -1, Q, same ? q.i - 1 : q.i, same ? -1 : 1, eps);
  // If they have to cross somewhere, or never part, any fixed side will do as long as it is the same all the way.
  return (on || back || 1) * (flat ? dir : -dir);
}

const lo = (p: Piece) => Math.min(p.from, p.to),
  hi = (p: Piece) => Math.max(p.from, p.to);
const together = (p: Piece, q: Piece, eps: number) =>
  p.s !== q.s && Math.min(hi(p), hi(q)) - Math.max(lo(p), lo(q)) > eps;

/** How far a piece may move before it runs into a box or slips off the side of the box it meets. */
function limits(p: Piece, { pts, a, b }: Strand, flat: boolean, walls: Rect[]): [number, number] {
  let min = -Infinity,
    max = Infinity;
  const first = p.i === 1,
    last = p.i === pts.length - 1;
  const wall = (r: Rect) => {
    const [at, size, along, long] = flat ? [r.y, r.h, r.x, r.w] : [r.x, r.w, r.y, r.h],
      e = long * 0.02;
    if (hi(p) <= along + e || lo(p) >= along + long - e) return;
    if (at + size <= p.c) min = Math.max(min, at + size);
    else if (at >= p.c) max = Math.min(max, at);
  };
  walls.forEach(wall);
  if (!first) wall(a);
  if (!last) wall(b);
  const pad = (max - min) * 0.12;
  if (isFinite(pad)) {
    min += pad;
    max -= pad;
  }
  for (const [here, r] of [
    [first, a],
    [last, b],
  ] as const) {
    if (!here) continue;
    const [at, size] = flat ? [r.y, r.h] : [r.x, r.w],
      edge = size * (r.mid ? 0.2 : 0.1);
    min = Math.max(min, at + edge);
    max = Math.min(max, at + size - edge);
  }
  return [Math.min(min, p.c), Math.max(max, p.c)];
}

/** Spreads one set of pieces that touch each other, moving them as little as possible. */
function spread(set: Piece[], strands: Strand[], flat: boolean, walls: Rect[], gap: number, eps: number) {
  set.sort((p, q) => p.c - q.c || p.s - q.s || p.i - q.i);
  // Pieces that lie on exactly the same line are put in the order that makes the fewest crossings. Ones that do not
  // run beside each other can share a lane.
  const lanes: { c: number; set: Piece[] }[] = [];
  for (let i = 0; i < set.length;) {
    let j = i + 1;
    while (j < set.length && set[j].c - set[j - 1].c < eps) j++;
    const run = set.slice(i, j),
      base = lanes.length;
    if (run.length > 1 && run.length <= 80) {
      const score = new Map(run.map((p) => [p, 0]));
      run.forEach((p, k) => {
        for (const q of run.slice(k + 1))
          if (together(p, q, eps)) {
            const o = order(strands, p, q, flat, eps);
            score.set(p, score.get(p)! + o);
            score.set(q, score.get(q)! - o);
          }
      });
      run.sort((p, q) => score.get(p)! - score.get(q)!);
    }
    for (const p of run) {
      let at = lanes.length;
      while (at > base && !lanes[at - 1].set.some((q) => together(p, q, eps))) at--;
      if (lanes[at]) lanes[at].set.push(p);
      else lanes.push({ c: p.c, set: [p] });
    }
    i = j;
  }
  // Lanes that are too close join a block. Blocks are kept centred on where their lanes were.
  const blocks: { sum: number; from: number; n: number }[] = [];
  lanes.forEach((l, k) => {
    let b = { sum: l.c - k * gap, from: k, n: 1 };
    for (let p = blocks.at(-1); p && p.sum / p.n > b.sum / b.n; p = blocks.at(-1)) {
      blocks.pop();
      b = { sum: p.sum + b.sum, from: p.from, n: p.n + b.n };
    }
    blocks.push(b);
  });
  for (const b of blocks) {
    const mine = lanes.slice(b.from, b.from + b.n);
    if (b.n === 1) {
      for (const p of mine[0].set) p.x = p.c;
      continue;
    }
    let min = -Infinity,
      max = Infinity;
    const own = new Map<Piece, [number, number]>();
    for (const l of mine)
      for (const p of l.set) {
        const m = limits(p, strands[p.s], flat, walls);
        own.set(p, m);
        min = Math.max(min, m[0]);
        max = Math.min(max, m[1]);
      }
    let mid = mine.reduce((s, l) => s + l.c, 0) / b.n,
      step = gap;
    if (max > min) {
      step = Math.min(gap, (max - min) / (b.n - 1));
      const half = (step * (b.n - 1)) / 2;
      mid = Math.min(Math.max(mid, min + half), max - half);
    }
    const held = mine.flatMap((l, k) => (l.set.some((p) => p.held) ? [k] : []));
    let first = (b.n - 1) / 2;
    if (held.length) {
      // Lines that were given the same place share it evenly. The rest go beside them, as far as there is room.
      first = held.reduce((s, k) => s + k, 0) / held.length;
      mid = held.reduce((s, k) => s + mine[k].c, 0) / held.length;
      step = gap;
      mine.forEach((l, k) => {
        if (k === first || held.includes(k)) return;
        for (const p of l.set) step = Math.min(step, (own.get(p)![k > first ? 1 : 0] - mid) / (k - first));
      });
      step = Math.max(step, gap * 0.3);
    }
    mine.forEach((l, k) => {
      for (const p of l.set) {
        const m = own.get(p)!;
        p.x = Math.min(Math.max(mid + (k - first) * step, m[0]), m[1]);
      }
    });
  }
}

/** Moves every piece of one direction that needs it. */
function sort(pieces: Piece[], strands: Strand[], flat: boolean, walls: Rect[], gap: number, eps: number) {
  const parent = pieces.map((_, i) => i);
  const find = (i: number): number => {
    while (parent[i] !== i) i = parent[i] = parent[parent[i]];
    return i;
  };
  // Spreading one set can push it into the next, so look again until nothing touches.
  for (let round = 0; round < 6; round++) {
    const by = pieces.map((_, i) => i).sort((i, j) => pieces[i].x - pieces[j].x);
    let joined = false;
    by.forEach((i, k) => {
      for (let m = k + 1; m < by.length && pieces[by[m]].x - pieces[i].x < gap * 0.99; m++) {
        const p = find(i),
          q = find(by[m]);
        if (p !== q && together(pieces[i], pieces[by[m]], eps)) {
          parent[p] = q;
          joined = true;
        }
      }
    });
    if (!joined) return;
    const sets = new Map<number, Piece[]>();
    pieces.forEach((p, i) => {
      const r = find(i),
        set = sets.get(r);
      if (set) set.push(p);
      else sets.set(r, [p]);
    });
    for (const set of sets.values()) if (set.length > 1) spread(set, strands, flat, walls, gap, eps);
  }
}

/** How far a round or pointed outline is inside its rectangle, at a distance t from the middle of a side (0 to 1). */
function inset(r: Anchor, flat: boolean, t: number): number {
  const deep = (flat ? r.w : r.h) / 2;
  switch (r.shape) {
    case 'ellipse':
      return deep * (1 - Math.sqrt(1 - t * t));
    case 'diamond':
      return deep * t;
    case 'hexagon':
      return flat ? Math.min(r.w * 0.16, r.h * 0.4) * t : 0;
    case 'pill': {
      const round = Math.min(r.w, r.h) / 2,
        half = (flat ? r.h : r.w) / 2,
        over = Math.max(0, t * half - (half - round));
      return round - Math.sqrt(Math.max(0, round * round - over * over));
    }
  }
  return 0;
}

/**
 * The same paths, with pieces that ran along each other moved apart. gap is the distance to aim for; it gets smaller
 * where there is no room. eps is the distance under which two lines count as the same line.
 */
export function separate(strands: Strand[], walls: Rect[], gap: number, eps: number): Pt[][] {
  const level: Piece[] = [],
    upright: Piece[] = [];
  const flats = strands.map(({ pts, via }, s) => {
    const first = startsFlat(pts);
    for (let i = 1; i < pts.length; i++) {
      const flat = first === (i % 2 === 1),
        [along, across] = flat ? [0, 1] : [1, 0],
        c = pts[i][across];
      const from = pts[i - 1][along],
        to = pts[i][along],
        held = !!via?.some(
          (v) =>
            Math.abs(v[across] - c) < eps && v[along] > Math.min(from, to) - eps && v[along] < Math.max(from, to) + eps,
        );
      (flat ? level : upright).push({ s, i, c, from, to, x: c, held });
    }
    return first;
  });
  sort(level, strands, true, walls, gap, eps);
  sort(upright, strands, false, walls, gap, eps);
  const out = strands.map(({ pts }) => pts.map(([x, y]): Pt => [x, y]));
  for (const [pieces, across] of [
    [level, 1],
    [upright, 0],
  ] as const)
    for (const p of pieces) if (p.x !== p.c) out[p.s][p.i - 1][across] = out[p.s][p.i][across] = p.x;
  // Away from the middle of its side, a round shape is further off.
  out.forEach((pts, s) => {
    const { a, b } = strands[s],
      n = pts.length - 1;
    for (const [r, end, next, flat] of [
      [a, 0, 1, flats[s]],
      [b, n, n - 1, flats[s] === (n % 2 === 1)],
    ] as const) {
      if (!r.mid || !r.shape) continue;
      const [along, across] = flat ? [0, 1] : [1, 0],
        [at, size] = flat ? [r.y, r.h] : [r.x, r.w],
        t = Math.min(1, Math.abs(pts[end][across] - at - size / 2) / (size / 2 || 1));
      if (t > 0.001) pts[end][along] -= Math.sign(pts[next][along] - pts[end][along]) * inset(r, flat, t);
    }
  });
  return out;
}
