import { expect, test } from 'vitest';
import { linksOf, wayOf } from '../src/links';
import { Diagram, type Box, type Edge } from '../src/model';

const box = (id: string, kids: Box[] = []) =>
  ({ id, kind: 'service', name: id, x: 10, y: 10, w: 100, h: 80, kids }) as unknown as Box;
/** a holds a1 and a2; b holds b1; c is on its own. */
const make = (...edges: Partial<Edge>[]) =>
  new Diagram({
    root: box('root', [box('a', [box('a1'), box('a2')]), box('b', [box('b1')]), box('c')]),
    edges: edges.map((e, i) => ({ id: 'e' + i, ...e }) as Edge),
  });
const seen = (D: Diagram, id: string) =>
  linksOf(D, D.byId.get(id)!).map((l) => [l.way, l.own.id, l.other.id].join(' '));

test('links of a box include those of everything inside it, but not the ones that stay inside', () => {
  const D = make({ from: 'a1', to: 'b1' }, { from: 'c', to: 'a' }, { from: 'a1', to: 'a2' }, { from: 'b', to: 'c' });
  expect(seen(D, 'a')).toEqual(['out a1 b1', 'in a c']);
  expect(seen(D, 'a1')).toEqual(['out a1 b1', 'out a1 a2']);
  expect(seen(D, 'b')).toEqual(['in b1 a1', 'out b c']);
  expect(seen(D, 'root')).toEqual([]);
});

test('the arrowheads say which way a line runs', () => {
  const D = make(
    { from: 'a', to: 'c', tail: 'arrow', head: 'none' },
    { from: 'a', to: 'c', heads: 'both' },
    { from: 'a', to: 'c', heads: 'none' },
    { from: 'a', to: 'c', tail: 'zero-many', head: 'one' },
    { from: 'a', to: 'c', tail: 'diamond', head: 'none' },
  );
  expect(seen(D, 'a').map((s) => s.split(' ')[0])).toEqual(['in', 'both', 'both', 'out', 'out']);
  expect(seen(D, 'c').map((s) => s.split(' ')[0])).toEqual(['out', 'both', 'both', 'in', 'in']);
});

test('a line between two selected boxes runs both ways, others keep their direction', () => {
  const D = make({ from: 'a1', to: 'b' }, { from: 'c', to: 'b1' }, { from: 'a1', to: 'a2' }),
    some = new Set(['a', 'b'].map((i) => D.byId.get(i)!));
  expect(D.edges.map((e) => wayOf(D, e, some))).toEqual(['both', 'in', null]);
});
