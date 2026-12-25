// Takes an arrow through the points it was told to pass, with level and upright pieces only. No screen or browser code.
import { isLeaf, isRow } from './library';
import { UNIT, type Box, type Diagram, type Edge } from './model';
import { crossings, direct, route, type Anchor, type Pt, type Rect } from './routes';

const inside = (r: Rect, [x, y]: Pt) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;

/** Ways from a box to a point: straight, with one corner, and with a short stub first. */
function leave(R: Anchor, P: Pt, gap: number): Pt[][] {
  const out: Pt[][] = [];
  for (const flat of R.flat ? [true] : [true, false]) {
    // Worked out for leaving sideways. Leaving up or down is the same with x and y swapped.
    const turn = (x: number, y: number): Pt => (flat ? [x, y] : [y, x]),
      [x, y] = turn(...P),
      [lo, size, side, long] = flat ? [R.x, R.w, R.y, R.h] : [R.y, R.h, R.x, R.w],
      hi = lo + size,
      mid = side + long / 2,
      edge = long * (R.mid ? 0.2 : 0.1),
      from = x > hi ? hi : lo;
    if ((x < lo || x > hi) && y >= side + edge && y <= side + long - edge) out.push([turn(from, y), P]);
    if (x <= lo - gap / 2 || x >= hi + gap / 2) out.push([turn(from, mid), turn(x, mid), P]);
    for (const [at, stub] of [
      [lo, lo - gap],
      [hi, hi + gap],
    ])
      out.push([turn(at, mid), turn(stub, mid), turn(stub, y), P]);
  }
  return out;
}

interface Way {
  pts: Pt[];
  cost: number;
  /** The way it is heading: 0 right, 1 down, 2 left, 3 up. */
  dir: number;
}

/**
 * The path through the points, in order. Where it needs a corner between two of them, it takes the one that runs
 * through the fewest boxes, and then the one that gives the fewest bends. Points inside the box at either end are left
 * out. Null when no points remain.
 */
export function steer(A: Anchor, B: Anchor, via: Pt[], boxes: Rect[], gap: number): Pt[] | null {
  let i = 0,
    j = via.length;
  while (i < j && inside(A, via[i])) i++;
  while (j > i && inside(B, via[j - 1])) j--;
  const stops = via.slice(i, j);
  if (!stops.length) return null;
  const walls = [...boxes, A, B],
    tiny = gap * 1e-6,
    bend = gap * 1e3;
  const walk = (w: Way, pts: Pt[]): Way => {
    let { cost, dir } = w;
    const path = [...w.pts];
    for (const [x, y] of pts) {
      const p = path.at(-1);
      if (!p) {
        path.push([x, y]);
        continue;
      }
      const dx = x - p[0],
        dy = y - p[1];
      if (Math.abs(dx) <= tiny && Math.abs(dy) <= tiny) continue;
      const flat = Math.abs(dx) > Math.abs(dy),
        now = flat ? (dx > 0 ? 0 : 2) : dy > 0 ? 1 : 3,
        q: Pt = flat ? [x, p[1]] : [p[0], y];
      cost += Math.abs(dx) + Math.abs(dy) + crossings([p, q], walls) * bend * 1e3;
      if (dir >= 0 && dir !== now) cost += (dir + now) % 2 ? bend : bend * 100; // doubling back hides a piece
      dir = now;
      path.push(q);
    }
    return { pts: path, cost, dir };
  };
  // When it makes no other difference, it leaves and arrives the way it would by itself.
  const plain = direct(A, B),
    flatAt = (p?: Pt, q?: Pt) => !p || !q || Math.abs(p[0] - q[0]) >= Math.abs(p[1] - q[1]);
  const taste = (pts: Pt[], p?: Pt, q?: Pt) => (plain && flatAt(pts[0], pts[1]) !== flatAt(p, q) ? bend * 0.4 : 0);
  /** Only the best way to be heading in each direction can be part of the best path. */
  const best = (ways: Way[]) =>
    [0, 1, 2, 3, -1].flatMap((d) => {
      const list = ways.filter((w) => w.dir === d);
      return list.length ? [list.reduce((a, b) => (b.cost < a.cost ? b : a))] : [];
    });
  let ways = best(
    leave(A, stops[0], gap).map((pts) => walk({ pts: [], cost: taste(pts, plain?.[0], plain?.[1]), dir: -1 }, pts)),
  );
  for (const q of stops.slice(1))
    ways = best(
      ways.flatMap((w) => {
        const p = w.pts.at(-1)!;
        return [walk(w, [[q[0], p[1]], q]), walk(w, [[p[0], q[1]], q])];
      }),
    );
  const ends = leave(B, stops.at(-1)!, gap);
  ways = ways.flatMap((w) =>
    ends.map((pts) =>
      walk({ ...w, cost: w.cost + taste(pts, plain?.at(-1), plain?.at(-2)) }, [...pts].reverse().slice(1)),
    ),
  );
  const { pts } = ways.reduce((a, b) => (b.cost < a.cost ? b : a));
  // Pieces have to take turns between level and upright, so points along a straight piece go.
  const out: Pt[] = [];
  for (const p of pts) {
    const flat = (a: Pt, b: Pt) => a[1] === b[1];
    while (out.length > 1 && flat(out.at(-2)!, out.at(-1)!) === flat(out.at(-1)!, p)) out.pop();
    if (out.length && out.at(-1)![0] === p[0] && out.at(-1)![1] === p[1]) continue;
    out.push(p);
  }
  return out.length > 1 ? out : null;
}

/** The boxes that an arrow passes behind, seen from the box that holds both its ends, with everything closed. */
export function behind(D: Diagram, e: Edge): Box[] {
  const [a, b] = D.ends(e),
    top = D.shared(a, b);
  if (a === top || b === top) return [];
  const depth = D.path(top).length,
    [p, q] = [D.path(a)[depth], D.path(b)[depth]],
    others = top.kids.filter((k) => k !== p && k !== q && !isLeaf(k.kind) && k.kind !== 'group'),
    gap = UNIT * 0.026;
  const as = (n: Box): Anchor => ({
    x: n.x,
    y: n.y,
    w: n.w,
    h: n.h,
    mid: !!n.shape && n.shape !== 'cylinder',
    flat: isRow(n.kind),
  });
  const pts = (e.via && steer(as(p), as(q), e.via, others, gap)) || route(as(p), as(q), others, gap);
  return pts ? others.filter((k) => crossings(pts, [k])) : [];
}
