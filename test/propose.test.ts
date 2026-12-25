import { describe, expect, test } from 'vitest';
import { find, locate, outline, read } from '../src/ask';
import { Diagram, UNIT, interiorH, type Box, type DiagramData } from '../src/model';
import { propose, type Edit, type Stop } from '../src/propose';
import sample from '../src/sample.json';
import { stress } from '../src/stress';

const shop = () => new Diagram(structuredClone(sample) as unknown as DiagramData);
const plain = (d: Diagram) => JSON.stringify(d);
/** What the diagram becomes when a suggestion is accepted. */
const accepted = (D: Diagram, edits: Edit[]) => {
  const before = plain(D),
    p = propose(D, edits);
  expect(plain(D)).toBe(before); // suggesting changes nothing
  const back = D.apply(structuredClone(p.ops));
  const after = plain(D);
  D.apply(back);
  expect(JSON.parse(plain(D))).toEqual(JSON.parse(before)); // and accepting can be undone
  D.apply(structuredClone(p.ops));
  expect(plain(D)).toBe(after);
  return p;
};
const overlaps = (p: Box) => {
  const solid = p.kids.filter((k) => k.kind !== 'note' && k.kind !== 'text' && k.kind !== 'ink'),
    bad: string[] = [];
  solid.forEach((a, i) =>
    solid.slice(i + 1).forEach((b) => {
      if (a.x < b.x + b.w - 0.1 && b.x < a.x + a.w - 0.1 && a.y < b.y + b.h - 0.1 && b.y < a.y + a.h - 0.1)
        bad.push(a.name + ' on ' + b.name);
    }),
  );
  return bad;
};
const fits = (p: Box) =>
  p.kids.every((k) => k.x >= -0.1 && k.y >= -0.1 && k.x + k.w <= UNIT + 0.1 && k.y + k.h <= interiorH(p) + 0.1);

describe('what a model reads', () => {
  test('the outline goes as deep as asked, with arrows', () => {
    const D = shop(),
      t = outline(D, D.root, 1);
    expect(t).toMatch(/^Online shop #root \(system\)/);
    expect(t).toMatch(/\n {2}Orders service #orders \(service\).*\[5 inside\]/);
    expect(t).not.toMatch(/\n {4}Checkout #checkout/);
    expect(t).toMatch(/Arrows:\n.*(->|<->)/);
    expect(outline(D, D.root, 2)).toMatch(/\n {4}Checkout #checkout/);
  });
  test('boxes are found by id, name and path, and a name shared by several is refused', () => {
    const D = shop();
    expect(locate(D, '#orders').name).toBe('Orders service');
    expect(locate(D, 'orders service').id).toBe('orders');
    expect(locate(D, 'Orders service / Checkout').id).toBe('checkout');
    expect(locate(D, 'Orders database / orders').id).toBe('t_orders');
    expect(() => locate(D, 'nope')).toThrow(/no box called/);
    D.apply([{ t: 'set', id: 'cat', v: { name: 'Orders service' } }]);
    expect(() => locate(D, 'Orders service')).toThrow(
      /2 boxes[\s\S]*#orders[\s\S]*#cat|2 boxes[\s\S]*#cat[\s\S]*#orders/,
    );
  });
  test('find and read', () => {
    expect(find(shop(), 'checkout').split('\n')[0]).toMatch(/Checkout #checkout/);
    expect(find(shop(), 'zzzz')).toBe('Nothing found.');
    const D = shop();
    expect(read(D, locate(D, '#orders'))).toMatch(/Inside:[\s\S]*Checkout[\s\S]*Arrows:/);
  });
  test('a huge diagram gives a short answer', () => {
    const D = new Diagram(stress());
    expect(outline(D, D.root, 6).length).toBeLessThan(120000);
  });
});

describe('what a model suggests', () => {
  test('a box next to another, joined to it', () => {
    const D = shop();
    const p = accepted(D, [
      { do: 'add', in: 'Orders service', name: 'Price cache', key: 'c', type: 'Cache', near: 'Checkout' },
      { do: 'connect', from: 'Checkout', to: 'c', label: 'reads' },
    ]);
    const n = locate(D, 'Price cache');
    expect(n).toMatchObject({ kind: 'database', shape: 'cylinder', color: 'red' });
    expect(D.up(n)!.id).toBe('orders');
    expect(overlaps(D.up(n)!)).toEqual([]);
    expect(fits(D.up(n)!)).toBe(true);
    expect(p.places).toEqual(['orders']);
  });
  test('a whole nested system in one go', () => {
    const D = shop();
    accepted(D, [
      { do: 'add', in: '#root', name: 'Shipping service', key: 's', type: 'Service', near: '#orders' },
      ...['API', 'Planner', 'Label maker', 'Tracker'].map((name): Edit => ({ do: 'add', in: 's', name, key: name })),
      { do: 'connect', from: 'API', to: 'Planner' },
      { do: 'connect', from: 'Planner', to: 'Label maker' },
      { do: 'connect', from: '#orders', to: 'API' },
      { do: 'add', in: '#root', name: 'Shipping database', key: 'db', type: 'Database' },
      { do: 'connect', from: 's', to: 'db' },
      { do: 'add', in: 'db', name: 'shipments', key: 't' },
      ...['id', 'order_id', 'state', 'sent_at'].map((name): Edit => ({
        do: 'add',
        in: 't',
        name,
        description: 'text',
      })),
    ]);
    for (const name of ['Shipping service', 'Shipping database', 'shipments']) {
      const n = locate(D, name);
      expect(n.kids.length).toBeGreaterThan(0);
      expect(overlaps(n)).toEqual([]);
      expect(fits(n)).toBe(true);
    }
    expect(overlaps(D.root)).toEqual([]);
    expect(locate(D, 'shipments').kids.map((k) => k.kind)).toEqual(['column', 'column', 'column', 'column']);
  });
  test('a full box is rearranged to make room, and says so', () => {
    const D = shop();
    const p = accepted(
      D,
      Array.from({ length: 14 }, (_, i): Edit => ({ do: 'add', in: '#pay', name: 'Part ' + i })),
    );
    expect(p.lines.at(-1)).toMatch(/Rearrange .*Payments service/);
    expect(overlaps(D.byId.get('pay')!)).toEqual([]);
    expect(fits(D.byId.get('pay')!)).toBe(true);
  });
  test('a new column joins the others in the table', () => {
    const D = shop();
    accepted(D, [{ do: 'add', in: '#t_orders', name: 'coupon', description: 'text' }]);
    const t = D.byId.get('t_orders')!;
    expect(t.kids.at(-1)!.name).toBe('coupon');
    expect(overlaps(t)).toEqual([]);
    expect(fits(t)).toBe(true);
  });
  test('moving and deleting take the arrows along', () => {
    const D = shop();
    const p = accepted(D, [
      { do: 'move', box: '#history', in: '#cat' },
      { do: 'delete', box: '#ordersdb' },
      { do: 'set', box: '#pay', name: 'Billing', description: 'Takes money' },
    ]);
    expect(p.D.byId.has('ordersdb')).toBe(true); // still there to be looked at, marked
    expect(p.marks.get('ordersdb')).toBe('delete');
    expect(D.byId.has('ordersdb')).toBe(false);
    expect(D.edges.every((e) => D.byId.has(e.from) && D.byId.has(e.to))).toBe(true);
    expect(D.up(D.byId.get('history')!)!.id).toBe('cat');
    expect(overlaps(D.byId.get('cat')!)).toEqual([]);
    expect(D.byId.get('pay')!.name).toBe('Billing');
  });
  test('an arrow into a box that swallows its other end is removed', () => {
    const D = shop();
    D.apply([{ t: 'eadd', e: { id: 'x', from: 'pay', to: 'cat' } }]);
    accepted(D, [{ do: 'move', box: '#pay', in: '#cat' }]);
    expect(D.edgeById.has('x')).toBe(false);
  });
  test('arrows can be changed and deleted', () => {
    const D = shop(),
      [a, b] = D.edges;
    accepted(D, [
      { do: 'set_arrow', arrow: '#' + a.id, label: 'new words', dashed: true },
      { do: 'delete', arrow: b.id },
    ]);
    expect(D.edgeById.get(a.id)).toMatchObject({ label: 'new words', dash: 1 });
    expect(D.edgeById.has(b.id)).toBe(false);
  });
  test('one bad change refuses them all, and says which', () => {
    const D = shop(),
      before = plain(D);
    const bad = (e: Edit) => () => propose(D, [{ do: 'add', in: '#root', name: 'Fine' }, e]);
    expect(bad({ do: 'delete', box: '#root' })).toThrow(/Change 2 \(delete\).*nothing was suggested/);
    expect(bad({ do: 'move', box: '#orders', in: '#checkout' })).toThrow(/inside itself/);
    expect(bad({ do: 'connect', from: '#orders', to: '#checkout' })).toThrow(/one holds the other/);
    expect(bad({ do: 'add', in: '#root', name: 'x', type: 'Spaceship' })).toThrow(/not a type/);
    expect(bad({ do: 'add', in: '#root', name: 'x', icon: 'constructor' })).toThrow(/no icon/);
    expect(bad({ do: 'add', in: '#s21', name: 'x' })).toThrow(/cannot hold/);
    expect(plain(D)).toBe(before);
  });
  test('worked out again after an edit, new boxes keep their ids', () => {
    const D = shop(),
      ids: string[] = [],
      edits: Edit[] = [{ do: 'add', in: '#root', name: 'New one' }];
    const a = propose(D, edits, ids).ops;
    D.apply([{ t: 'set', id: 'pay', v: { name: 'Other' } }]);
    const b = propose(D, edits, ids).ops;
    expect((a[0] as { n: Box }).n.id).toBe((b[0] as { n: Box }).n.id);
  });
  test('fields and methods get the same height, in the order given', () => {
    const D = shop(),
      rows = ['a', 'b', 'c()', 'd()'],
      order = () => [...locate(D, 'Thing').kids].sort((x, y) => x.y - y.y).map((n) => n.name);
    accepted(D, [
      { do: 'add', in: '#checkout', name: 'Thing', key: 't', type: 'Class' },
      ...rows.map((name): Edit => ({ do: 'add', in: 't', name, type: name.endsWith(')') ? 'Method' : 'Field' })),
    ]);
    expect(order()).toEqual(rows);
    const hs = locate(D, 'Thing').kids.map((n) => n.h);
    expect(Math.max(...hs) - Math.min(...hs)).toBeLessThan(0.01);
    accepted(D, [{ do: 'add', in: 'Thing', name: 'a2', type: 'Field', near: 'Thing / a' }]);
    expect(order()).toEqual(['a', 'a2', 'b', 'c()', 'd()']);
    // A class laid out badly by an earlier version is put right by tidying it.
    const [a, , c] = locate(D, 'Thing').kids;
    D.apply([
      { t: 'set', id: a.id, v: { y: 700, h: 5 } },
      { t: 'set', id: c.id, v: { y: 80, h: 300 } },
    ]);
    accepted(D, [{ do: 'tidy', in: 'Thing' }]);
    expect(order()).toEqual(['a2', 'b', 'a', 'c()', 'd()']);
    expect(overlaps(locate(D, 'Thing'))).toEqual([]);
    expect(fits(locate(D, 'Thing'))).toBe(true);
  });
  test('a line can be sent past the side of a box, through points, and back to automatic', () => {
    const D = shop(),
      top = D.byId.get('orders')!,
      check = D.byId.get('checkout')!;
    const p = accepted(D, [
      { do: 'connect', from: '#ordersapi', to: '#outbox', label: 'x', path: [{ beside: '#checkout', side: 'below' }] },
      { do: 'set_arrow', arrow: 'e7', path: [{ x: 320, y: 60 }] },
    ]);
    const e = D.edges.find((q) => q.label === 'x')!;
    expect(e.via).toHaveLength(1);
    expect(e.via![0][0]).toBeCloseTo(check.x + check.w / 2);
    expect(e.via![0][1]).toBeGreaterThan(check.y + check.h);
    expect(D.edgeById.get('e7')!.via).toEqual([[320, 60]]);
    expect(p.notes).toEqual([]);
    expect(read(D, top)).toMatch(/arrow #e7\), path in Orders service #orders: \(320, 60\)/);
    accepted(D, [{ do: 'set_arrow', arrow: 'e7', path: [] }]);
    expect('via' in D.edgeById.get('e7')!).toBe(false);
  });
  test('a path beside a box that the same suggestion places uses its final position', () => {
    const D = shop();
    accepted(D, [
      { do: 'add', in: '#orders', name: 'Gate', key: 'g', near: '#history' },
      { do: 'connect', from: '#ordersapi', to: '#outbox', label: 'x', path: [{ beside: 'g', side: 'above' }] },
      { do: 'tidy', in: '#orders' },
    ]);
    const g = locate(D, 'Gate'),
      [x, y] = D.edges.find((q) => q.label === 'x')!.via![0];
    expect(x).toBeCloseTo(g.x + g.w / 2);
    expect(y).toBeLessThan(g.y);
    expect(y).toBeGreaterThan(g.y - 30);
  });
  test('a path that cannot work is refused, and one behind a box is pointed out', () => {
    const D = shop(),
      go = (path: Stop[]) => propose(D, [{ do: 'set_arrow', arrow: 'e8', path }]);
    expect(() => go([{ beside: '#pay', side: 'above' }])).toThrow(/Change 1 \(set_arrow\).*Payments.* is not in/);
    expect(() => go([{ x: NaN, y: 1 }])).toThrow(/either x and y/);
    expect(go([{ x: 500, y: 200 }]).notes[0]).toMatch(/still passes behind Checkout #checkout/);
  });
});
