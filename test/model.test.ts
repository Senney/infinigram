import { describe, expect, test } from 'vitest';
import { arrange } from '../src/layout';
import { Diagram, type Box, type DiagramData } from '../src/model';
import { crossings, route } from '../src/routes';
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
