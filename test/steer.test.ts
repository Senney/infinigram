import { describe, expect, test } from 'vitest';
import { separate } from '../src/lanes';
import { Diagram, type Box, type Edge } from '../src/model';
import { crossings, type Pt, type Rect } from '../src/routes';
import { steer } from '../src/steer';
import { tidyOps } from '../src/tidy';

const at = (x: number, y: number, w = 100, h = 100): Rect => ({ x, y, w, h });
const passes = (pts: Pt[], [x, y]: Pt) =>
  pts.some((q, i) => {
    const p = pts[i - 1];
    return (
      !!p &&
      Math.min(p[0], q[0]) <= x &&
      x <= Math.max(p[0], q[0]) &&
      Math.min(p[1], q[1]) <= y &&
      y <= Math.max(p[1], q[1])
    );
  });
/** Level and upright pieces that take turns. */
const square = (pts: Pt[]) =>
  pts.every((p, i) => !i || (p[0] === pts[i - 1][0]) !== (p[1] === pts[i - 1][1])) &&
  pts.every((p, i) => i < 2 || (p[0] === pts[i - 1][0]) !== (pts[i - 1][0] === pts[i - 2][0]));

describe('steered arrows', () => {
  const a = at(0, 0),
    b = at(600, 0);
  test('one point below makes the line dip under what is between', () => {
    expect(steer(a, b, [[350, 200]], [at(300, 0)], 26)).toEqual([
      [50, 100],
      [50, 200],
      [650, 200],
      [650, 100],
    ]);
  });
  test('a point level with both boxes sets where the line leaves and arrives', () => {
    expect(steer(a, b, [[350, 30]], [], 26)).toEqual([
      [100, 30],
      [600, 30],
    ]);
  });
  test('every corner given is every corner drawn', () => {
    const via: Pt[] = [
      [200, 50],
      [200, -80],
      [400, -80],
      [400, 300],
      [650, 300],
    ];
    expect(steer(a, b, via, [], 26)).toEqual([[100, 50], ...via, [650, 100]]);
  });
  test('points in one of the two boxes are left out', () => {
    expect(steer(a, b, [[50, 50]], [], 26)).toBeNull();
    const pts = steer(
      a,
      b,
      [
        [50, 50],
        [350, 200],
      ],
      [],
      26,
    )!;
    expect(pts[1]).toEqual([50, 200]);
  });
  test('any points give a square path through all of them, whatever the size on screen', () => {
    let seed = 7;
    const rnd = (n: number) => ((seed = (seed * 16807) % 2147483647) % n) - n / 4;
    for (let i = 0; i < 400; i++) {
      const via = Array.from({ length: 1 + (i % 5) }, (): Pt => [rnd(1200), rnd(700)]).filter(
        ([x, y]) => ![a, b].some((r) => x >= r.x - 1 && x <= r.x + 101 && y >= r.y - 1 && y <= r.y + 101),
      );
      if (!via.length) continue;
      const pts = steer(a, b, via, [at(300, 0)], 26)!;
      expect(square(pts), JSON.stringify([via, pts])).toBe(true);
      const big = (r: Rect) => at(r.x * 8, r.y * 8, r.w * 8, r.h * 8);
      const far = steer(
        big(a),
        big(b),
        via.map(([x, y]): Pt => [x * 8, y * 8]),
        [big(at(300, 0))],
        26 * 8,
      )!;
      expect(far.map(([x, y]) => [x / 8, y / 8])).toEqual(pts);
      if (via.length === 1) expect(passes(pts, via[0]), JSON.stringify([via, pts])).toBe(true);
    }
  });
  test('rows are only met at the sides', () => {
    const pts = steer({ ...a, flat: true }, { ...b, flat: true }, [[350, 200]], [], 26)!;
    expect(pts[0][1]).toBe(50);
    expect(pts.at(-1)![1]).toBe(50);
    expect(passes(pts, [350, 200])).toBe(true);
  });
  test('it keeps its place, and an automatic arrow makes room', () => {
    const line: Pt[] = [
      [100, 50],
      [600, 50],
    ];
    const [steered, other] = separate(
      [
        { pts: line, a, b, via: [[350, 50]] },
        { pts: line, a, b },
      ],
      [],
      10,
      0.01,
    );
    expect(steered).toEqual(line);
    expect(Math.abs(other[0][1] - 50)).toBeCloseTo(10);
  });
  test('two steered along the same line still come apart', () => {
    const pts = steer(a, b, [[350, 200]], [at(300, 0)], 26)!,
      s = { pts, a, b, via: [[350, 200]] as Pt[] };
    const [p, q] = separate([s, s], [at(300, 0)], 10, 0.01);
    expect(Math.abs(p[1][1] - q[1][1])).toBeCloseTo(10);
    expect(crossings(p, [at(300, 0)]) + crossings(q, [at(300, 0)])).toBe(0);
  });
});

describe('points of a steered arrow in the diagram', () => {
  const box = (id: string, x: number, y: number, kids: Box[] = [], w = 100): Box => ({
    id,
    kind: 'component',
    name: id,
    desc: '',
    code: '',
    x,
    y,
    w,
    h: 80,
    kids,
  });
  const fresh = (via: unknown = [[333.3, 77.7]]) =>
    new Diagram({
      root: { ...box('root', 0, 0, [box('a', 10, 10), box('b', 400, 10), box('g', 0, 300, [], 730)], 1000), h: 700 },
      edges: [{ id: 'e', from: 'a', to: 'b', via } as Edge],
    });
  test('they stay in place when both boxes are wrapped, and undo and redo are exact', () => {
    const D = fresh(),
      was = JSON.stringify(D);
    const back = D.apply([
      { t: 'mv', id: 'a', p: 'g' },
      { t: 'mv', id: 'b', p: 'g' },
    ]);
    const now = JSON.stringify(D),
      e = D.edgeById.get('e')!;
    expect(e.via![0]).not.toEqual([333.3, 77.7]);
    const [x, y] = D.convert(e.via![0], D.byId.get('g')!, D.root);
    expect(x).toBeCloseTo(333.3);
    expect(y).toBeCloseTo(77.7);
    const again = D.apply(back);
    expect(JSON.stringify(D)).toBe(was);
    const back2 = D.apply(again);
    expect(JSON.stringify(D)).toBe(now);
    D.apply(back2);
    expect(JSON.stringify(D)).toBe(was);
  });
  test('tidying makes the path automatic again', () => {
    const D = fresh();
    const back = D.apply(tidyOps(D, D.root, D.root.kids));
    expect('via' in D.edgeById.get('e')!).toBe(false);
    D.apply(back);
    expect(D.edgeById.get('e')!.via).toEqual([[333.3, 77.7]]);
  });
  test('a file with unusable points opens without them', () => {
    for (const bad of ['x', [], [[1]], [[1, null]], [[1, 'a']]]) expect('via' in fresh(bad).edges[0]).toBe(false);
  });
});
