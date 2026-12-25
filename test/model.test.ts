import { describe, expect, test } from 'vitest';
import { separate } from '../src/lanes';
import { arrange } from '../src/layout';
import { Diagram, type Box, type DiagramData } from '../src/model';
import { crossings, route, type Pt } from '../src/routes';
import sample from '../src/sample.json';

const box = (id: string, kids: Box[] = []): Box => ({
  id,
  kind: 'component',
  name: id,
  desc: '',
  code: '',
  x: 10,
  y: 10,
  w: 100,
  h: 80,
  kids,
});
const fresh = () =>
  new Diagram({
    root: { ...box('root', [box('a', [box('a1'), box('a2')]), box('b', [box('b1')])]), kind: 'system' },
    edges: [
      { id: 'e', from: 'a1', to: 'b1' },
      { id: 'f', from: 'a1', to: 'a2' },
    ],
  });
const plain = (d: Diagram) => JSON.parse(JSON.stringify(d));

describe('model', () => {
  test('every kind of change can be undone exactly', () => {
    const d = fresh(),
      before = plain(d);
    const back = d.apply([
      { t: 'set', id: 'a', v: { name: 'x', color: 'red' } },
      { t: 'add', p: 'b1', n: box('n') },
      { t: 'mv', id: 'a2', p: 'b', i: 0, v: { x: 5 } },
      { t: 'eadd', e: { id: 'g', from: 'n', to: 'a' } },
      { t: 'eset', id: 'e', v: { label: 'hi' } },
      { t: 'edel', id: 'f' },
      { t: 'asset', id: 'i', v: { name: 'pic', src: '' } },
    ]);
    expect(d.byId.get('a')!.name).toBe('x');
    expect(d.up(d.byId.get('a2')!)!.id).toBe('b');
    d.apply(back);
    expect(plain(d)).toEqual(before);
  });
  test('a failing batch changes nothing', () => {
    const d = fresh(),
      before = plain(d);
    expect(() =>
      d.apply([
        { t: 'set', id: 'a', v: { name: 'x' } },
        { t: 'del', id: 'a2' },
        { t: 'del', id: 'nope' },
      ]),
    ).toThrow();
    expect(plain(d)).toEqual(before);
  });
  test('a box cannot go inside itself', () => expect(() => fresh().apply([{ t: 'mv', id: 'a', p: 'a1' }])).toThrow());
  test('arrows show in the shared box and in each box they pass into', () => {
    const d = fresh(),
      ids = (n: string) =>
        d
          .edgesIn(d.byId.get(n)!)
          .map((e) => e.id)
          .sort();
    expect([ids('root'), ids('a'), ids('b')]).toEqual([['e'], ['e', 'f'], ['e']]);
    expect(d.linksBetweenKids(d.root).map((l) => l.map((n) => n.id))).toEqual([['a', 'b']]);
  });
  test('bad files are refused', () => {
    const bad = (root: unknown) => () => new Diagram({ root } as DiagramData);
    expect(bad(undefined)).toThrow();
    expect(bad({ id: 'r', kids: [box('a'), box('a')] })).toThrow();
    expect(bad({ id: 'r', kids: [{ ...box('q'), w: 0 }] })).toThrow();
  });
  test('the sample loads', () =>
    expect(new Diagram(structuredClone(sample) as unknown as DiagramData).byId.size).toBeGreaterThan(100));
});

const overlaps = (items: { id: string; w: number; h: number }[], at: Map<string, { x: number; y: number }>) => {
  let n = 0;
  for (const a of items)
    for (const b of items) {
      const p = at.get(a.id)!,
        q = at.get(b.id)!;
      if (a.id < b.id && p.x < q.x + b.w && q.x < p.x + a.w && p.y < q.y + b.h && q.y < p.y + a.h) n++;
    }
  return n;
};
describe('layout', () => {
  const items = Array.from({ length: 24 }, (_, i) => ({
    id: 'n' + String(i).padStart(2, '0'),
    w: 100 + (i % 3) * 40,
    h: 60 + (i % 4) * 30,
  }));
  test('nothing overlaps, with links, loops and loose boxes', () => {
    const links: [string, string][] = Array.from({ length: 16 }, (_, i) => [items[i].id, items[(i * 7 + 3) % 18].id]);
    const p = arrange(items, [...links, ['n00', 'n00'], ['n01', 'n00'], ['n00', 'n01'], ['n00', 'gone']]);
    expect(p.at.size).toBe(24);
    expect(overlaps(items, p.at)).toBe(0);
  });
  test('loose boxes fill the shape they are given', () => {
    const p = arrange(items, [], 2);
    expect(overlaps(items, p.at)).toBe(0);
    expect(p.w / p.h).toBeGreaterThan(1);
    expect(p.w / p.h).toBeLessThan(4);
  });
  test('a chain runs in the direction of its arrows', () => {
    const p = arrange(
      items.slice(0, 3),
      [
        ['n00', 'n01'],
        ['n01', 'n02'],
      ],
      3,
    );
    expect(p.at.get('n00')!.x).toBeLessThan(p.at.get('n01')!.x);
    expect(p.at.get('n01')!.x).toBeLessThan(p.at.get('n02')!.x);
  });
});

describe('arrows', () => {
  const at = (x: number, y: number, w = 100, h = 60) => ({ x, y, w, h });
  test('a clear way is one straight line', () =>
    expect(route(at(0, 0), at(300, 0), [at(0, 200)])).toEqual([
      [100, 30],
      [300, 30],
    ]));
  test('goes around a box in the way', () => {
    const wall = [at(200, -10, 100, 80)],
      pts = route(at(0, 0), at(400, 0), wall)!;
    expect(
      crossings(
        [
          [100, 30],
          [400, 30],
        ],
        wall,
      ),
    ).toBe(1);
    expect(crossings(pts, wall)).toBe(0);
    for (let i = 1; i < pts.length; i++) expect(pts[i][0] === pts[i - 1][0] || pts[i][1] === pts[i - 1][1]).toBe(true);
  });
  test('rows are met at their sides, and tables stacked above each other are joined around one side', () => {
    const row = { ...at(0, 0, 100, 10), flat: true },
      under = { ...at(20, 200, 100, 10), flat: true },
      pts = route(row, under)!;
    expect(pts[0][1]).toBe(5);
    expect(pts[0][1]).toBe(pts[1][1]);
    expect(pts[2][1]).toBe(pts[3][1]);
    expect(pts[1][0] > 120 || pts[1][0] < 0).toBe(true);
  });
  test('touching boxes get no arrow', () => expect(route(at(0, 0), at(10, 10))).toBeNull());
});

describe('arrows that share a way', () => {
  const at = (x: number, y: number, w = 100, h = 100) => ({ x, y, w, h });
  const strands = (pairs: [ReturnType<typeof at>, ReturnType<typeof at>][]) =>
    pairs.map(([a, b]) => ({ a, b, pts: route(a, b)! }));
  /** How often two paths cross or touch. */
  const meet = (p: Pt[], q: Pt[]) => {
    let n = 0;
    for (let i = 1; i < p.length; i++)
      for (let j = 1; j < q.length; j++)
        if (
          [0, 1].every(
            (k) =>
              Math.max(p[i - 1][k], p[i][k]) >= Math.min(q[j - 1][k], q[j][k]) &&
              Math.max(q[j - 1][k], q[j][k]) >= Math.min(p[i - 1][k], p[i][k]),
          )
        )
          n++;
    return n;
  };
  const clear = (all: Pt[][]) => {
    for (let i = 0; i < all.length; i++) for (let j = 0; j < i; j++) expect(meet(all[i], all[j])).toBe(0);
  };

  test('arrows between the same two boxes run side by side, whichever way they point', () => {
    const a = at(0, 0),
      b = at(400, 300),
      all = separate(
        strands([
          [a, b],
          [b, a],
          [a, b],
          [b, a],
        ]),
        [],
        10,
        0.01,
      );
    clear(all);
    const ys = all.map((p) => p.find(([x]) => x === 100)![1]).sort((p, q) => p - q);
    expect(ys.slice(1).map((y, i) => y - ys[i])).toEqual([10, 10, 10]);
  });
  test('arrows go on to the leaning sides of a slanted box, alone and side by side', () => {
    const slant = { ...at(200, 0), mid: true, shape: 'slant' as const },
      pairs: [ReturnType<typeof at>, ReturnType<typeof at>][] = [
        [at(0, 0), slant],
        [slant, at(400, 0)],
        [slant, at(400, 0)],
      ];
    const [into, ...out] = separate(strands(pairs), [], 10, 0.01);
    // The sides lean over by 12 in a height of 100.
    expect(into.at(-1)).toEqual([206, 50]);
    for (const [[x, y]] of out) expect(x).toBeCloseTo(300 - (12 * y) / 100);
    expect(out[0][0][1]).not.toBe(out[1][0][1]);
  });
  test('arrows from one box to several leave in an order that does not cross', () => {
    const a = at(0, 400);
    clear(
      separate(
        strands([
          [a, at(400, 800)],
          [a, at(400, 0)],
          [at(400, 600), a],
          [a, at(400, 200)],
        ]),
        [],
        10,
        0.01,
      ),
    );
  });
  test('they stay on the side of a small box and between the boxes around them', () => {
    const a = at(0, 0, 100, 20),
      b = at(130, 200, 100, 20),
      all = separate(strands(Array.from({ length: 9 }, () => [a, b])), [], 24, 0.01);
    clear(all);
    for (const p of all) {
      expect(p[0][1]).toBeGreaterThan(0);
      expect(p[0][1]).toBeLessThan(20);
      expect(p[1][0]).toBeGreaterThan(100);
      expect(p[1][0]).toBeLessThan(130);
    }
  });
  test('an arrow with nothing in its way is left alone, and panning changes nothing', () => {
    const make = (dx: number) =>
      separate(
        strands([
          [at(dx, 0), at(dx + 400, 300)],
          [at(dx, 0), at(dx + 400, 300)],
          [at(dx, 900), at(dx + 400, 900)],
        ]),
        [],
        10,
        0.01,
      );
    const still = make(0);
    expect(still[2]).toEqual([
      [100, 950],
      [400, 950],
    ]);
    expect(make(77)).toEqual(still.map((p) => p.map(([x, y]) => [x + 77, y])));
  });
});
