import { isDeepStrictEqual } from 'node:util';
import { isLeaf } from '../../../src/library';
import { endsOf, linksOf, wayOf } from '../../../src/links';
import { Diagram, type Box, type DiagramData, type Edge, type Op } from '../../../src/model';
import { Rng, clone, encodeOps, write } from '../lib/common';
import { sample, steered } from '../lib/diagrams';
import { box, boxes, random, rootOf } from '../lib/gen';

const r = new Rng('ops');
const plain = (D: Diagram) => JSON.parse(JSON.stringify(D.toJSON())) as DiagramData;
const order = (D: Diagram) => [...D.byId.keys()];
let fresh = 0;

function addOp(D: Diagram, p: Box): Op {
  const n = box(
    'a' + ++fresh,
    r.pick(['component', 'service', 'note'] as const),
    'added ' + fresh,
    r.int(0, 800),
    r.int(0, 500),
    r.int(40, 200),
    r.int(30, 150),
  );
  if (r.chance(0.3)) n.kids.push(box('a' + ++fresh, 'component', 'inside', 10, 10, 100, 80));
  return { t: 'add', p: p.id, n, ...(r.chance(0.5) ? { i: r.int(0, p.kids.length) } : {}) };
}

/** One change that fits the diagram as it is now, or now and then one that cannot be made. */
function change(D: Diagram): Op[] {
  const all = [...D.byId.values()],
    inner = all.filter((n) => D.up(n)),
    b = () => r.pick(inner),
    holders = all.filter((n) => !isLeaf(n.kind));
  const kind = r.pick([
    'add',
    'del',
    'set',
    'set',
    'mv',
    'mv',
    'mv',
    'eadd',
    'eadd',
    'edel',
    'eset',
    'eset',
    'asset',
    'reorder',
    'fail',
  ]);
  if (!inner.length || kind === 'add') return [addOp(D, r.pick(holders))];
  if (kind === 'del') {
    const n = b(),
      // The arrows go first, as they do in the app.
      gone = D.touching([n]).map((e): Op => ({ t: 'edel', id: e.id }));
    return [...gone, { t: 'del', id: n.id }];
  }
  if (kind === 'set') {
    const n = b();
    const v: Partial<Box> = r.pick([
      { name: 'renamed', desc: 'described' },
      { x: n.x + r.int(-50, 50), y: n.y + 7 },
      { color: r.pick(['red', 'blue', undefined]) },
      { shape: r.pick(['pill', 'diamond', undefined] as const), icon: r.pick(['server', undefined]) },
      { w: n.w * 1.5, h: n.h * 0.75 },
      { code: 'x = 1\ny = 2', kind: 'component' },
    ]);
    return [{ t: 'set', id: n.id, v }];
  }
  if (kind === 'mv') {
    const n = b(),
      to = holders.filter((p) => !D.inside(p, n));
    const p = r.pick(to);
    return [
      {
        t: 'mv',
        id: n.id,
        p: p.id,
        ...(r.chance(0.5) ? { i: r.int(0, p.kids.length) } : {}),
        ...(r.chance(0.7) ? { v: { x: r.int(0, 700), y: r.int(0, 400), w: r.int(50, 250), h: r.int(30, 180) } } : {}),
      },
    ];
  }
  if (kind === 'reorder') {
    const n = b();
    return [{ t: 'mv', id: n.id, p: D.up(n)!.id, i: r.int(0, D.up(n)!.kids.length - 1) }];
  }
  if (kind === 'eadd') {
    const a = b(),
      to = inner.filter((q) => !D.inside(q, a) && !D.inside(a, q));
    if (!to.length) return [addOp(D, D.root)];
    const e: Edge = { id: 'f' + ++fresh, from: a.id, to: r.pick(to).id, label: r.pick(['', 'new arrow']) };
    if (r.chance(0.4))
      e.via = [
        [r.int(0, 900), r.int(0, 600)],
        [r.int(0, 900), r.int(0, 600)],
      ];
    return [{ t: 'eadd', e, ...(r.chance(0.3) ? { i: r.int(0, D.edges.length) } : {}) }];
  }
  if (kind === 'edel' && D.edges.length) return [{ t: 'edel', id: r.pick(D.edges).id }];
  if (kind === 'eset' && D.edges.length) {
    const e = r.pick(D.edges);
    const v: Partial<Edge> = r.pick([
      { label: 'other words' },
      { dash: r.pick([1, undefined]), color: r.pick(['teal', undefined]) },
      { via: [[r.int(0, 900), r.int(0, 600)]] as [number, number][] },
      { via: undefined },
      { tail: 'diamond', head: 'open', heads: undefined },
    ]);
    return [{ t: 'eset', id: e.id, v }];
  }
  if (kind === 'asset')
    return [
      {
        t: 'asset',
        id: r.pick(['pic1', 'pic2']),
        v: r.chance(0.7) ? { name: 'picture', src: 'data:,x', ratio: 0.5 } : undefined,
      },
    ];
  const n = b();
  return [
    r.pick<Op>([
      { t: 'del', id: 'nothing' },
      { t: 'del', id: D.root.id },
      { t: 'set', id: 'nothing', v: { name: 'x' } },
      { t: 'mv', id: D.root.id, p: n.id },
      { t: 'mv', id: n.id, p: n.id },
      { t: 'mv', id: 'nothing', p: n.id },
      { t: 'mv', id: n.id, p: 'nothing' },
      { t: 'add', p: 'nothing', n: box('zz', 'component', 'z', 0, 0, 10, 10) },
      { t: 'add', p: D.root.id, n: box(n.id, 'component', 'same id', 0, 0, 10, 10) },
      { t: 'add', p: D.root.id, n: box('zz', 'component', 'no size', 0, 0, 0, 10) },
      { t: 'eadd', e: { id: 'f0', from: 'nothing', to: n.id } },
      { t: 'eadd', e: { id: D.edges[0]?.id ?? 'f0', from: n.id, to: 'nothing' } },
      ...(D.edges.length ? [{ t: 'eadd', e: { ...D.edges[0] } } as Op] : []),
      { t: 'edel', id: 'nothing' },
      { t: 'eset', id: 'nothing', v: { label: 'x' } },
      { t: 'paint', id: n.id } as unknown as Op,
    ]),
  ];
}

const cases: unknown[] = [];
function run(name: string, data: DiagramData, plan: ((D: Diagram) => Op[])[]) {
  const D = new Diagram(clone(data));
  const start = plain(D);
  const steps: unknown[] = [];
  for (const make of plan) {
    const before = plain(D);
    const ops = clone(make(D));
    const sent = encodeOps(ops);
    let back: Op[];
    try {
      back = D.apply(ops);
    } catch (err) {
      const after = plain(D);
      steps.push({
        ops: sent,
        error: (err as Error).message,
        after: isDeepStrictEqual(after, before) ? null : after,
        order: order(D),
        rev: D.rev,
      });
      continue;
    }
    const after = plain(D),
      step: Record<string, unknown> = { ops: sent, back: encodeOps(back), after, order: order(D) };
    const again = D.apply(back),
      undone = plain(D);
    Object.assign(step, { undone: isDeepStrictEqual(undone, before) ? null : undone, undoneOrder: order(D) });
    D.apply(again);
    const redone = plain(D);
    Object.assign(step, {
      redone: isDeepStrictEqual(redone, after) ? null : redone,
      redoneOrder: order(D),
      rev: D.rev,
    });
    steps.push(step);
  }
  cases.push({ name: `${cases.length}-${name}`, diagram: start, steps });
}

/** Several changes made as one step, each worked out on a copy that has the ones before it. */
const batch = (n: number, last?: Op) => (D: Diagram) => {
  const copy = new Diagram(plain(D)),
    ops: Op[] = [];
  for (let i = 0; i < n; i++) {
    const list = change(copy);
    try {
      copy.apply(clone(list));
    } catch {
      continue;
    }
    ops.push(...list);
  }
  return last ? [...ops, last] : ops;
};

for (let i = 0; i < 90; i++)
  run(
    'random',
    random(r, { depth: 2, most: 3, arrows: 0.8, via: true }),
    Array.from({ length: r.int(3, 6) }, () => (i % 3 ? change : batch(r.int(2, 4)))),
  );
for (let i = 0; i < 12; i++)
  run('fails-midway', random(r, { depth: 2, most: 4, arrows: 0.8, via: true }), [
    batch(r.int(2, 5), { t: 'del', id: 'nothing' }),
    change,
  ]);

// Moving boxes whose arrows have points, so that the points are measured in another box afterwards.
const nest = (): DiagramData => ({
  root: rootOf([
    box('A', 'service', 'A', 20, 100, 400, 320, {
      kids: [
        box('a1', 'component', 'a1', 80, 100, 300, 200, { kids: [box('a11', 'class', 'a11', 100, 100, 300, 200)] }),
        box('a2', 'component', 'a2', 600, 420, 300, 200),
      ],
    }),
    box('B', 'service', 'B', 520, 180, 420, 300, { kids: [box('b1', 'component', 'b1', 300, 200, 400, 300)] }),
  ]),
  edges: [
    {
      id: 'in',
      from: 'a11',
      to: 'a2',
      via: [
        [500, 200],
        [700, 250],
      ],
    },
    { id: 'out', from: 'a1', to: 'b1', via: [[480, 500]] },
    { id: 'plain', from: 'a2', to: 'B' },
    { id: 'deep', from: 'a11', to: 'b1', via: [[333.333, 111.111]] },
  ],
});
for (const [name, ops] of Object.entries({
  'a2-into-B': [{ t: 'mv', id: 'a2', p: 'B', v: { x: 10, y: 10 } }],
  'a1-into-B': [{ t: 'mv', id: 'a1', p: 'B', v: { x: 40, y: 90, w: 200, h: 140 } }],
  'a11-to-root': [{ t: 'mv', id: 'a11', p: 'root', v: { x: 450, y: 600, w: 120, h: 90 } }],
  'b1-into-a1': [{ t: 'mv', id: 'b1', p: 'a1' }],
  'A-into-B': [{ t: 'mv', id: 'A', p: 'B', v: { x: 20, y: 90, w: 500, h: 400 } }],
  'two-moves': [
    { t: 'mv', id: 'a1', p: 'root' },
    { t: 'mv', id: 'b1', p: 'A' },
  ],
  'there-and-back': [
    { t: 'mv', id: 'a2', p: 'root' },
    { t: 'mv', id: 'a2', p: 'A', i: 0 },
  ],
  'move-then-fail': [
    { t: 'mv', id: 'a1', p: 'B' },
    { t: 'mv', id: 'B', p: 'b1' },
  ],
} as Record<string, Op[]>))
  run('bent-' + name, nest(), [() => ops]);
for (let i = 0; i < 25; i++)
  run('bent-random', random(r, { depth: 3, most: 3, arrows: 1.2, via: true, notes: false }), [
    (D) => {
      const n =
        r.pick([...D.byId.values()].filter((q) => D.up(q) && D.touching([q]).some((e) => e.via))) ?? D.root.kids[0];
      const to = [...D.byId.values()].filter((p) => !D.inside(p, n) && p !== D.up(n) && !isLeaf(p.kind));
      return n && to.length ? [{ t: 'mv', id: n.id, p: r.pick(to).id, v: { x: r.int(0, 600), y: r.int(0, 400) } }] : [];
    },
  ]);

// ---------- what a diagram is like after it is opened ----------
const open: unknown[] = [];
const opening = (name: string, data: unknown) => {
  try {
    const D = new Diagram(clone(data) as DiagramData);
    open.push({ name, data, result: plain(D), order: order(D) });
  } catch (err) {
    open.push({ name, data, error: (err as Error).message });
  }
};
const two = (more: object = {}, edges: unknown[] = []) => ({
  root: {
    id: 'r',
    kind: 'system',
    kids: [
      { id: 'a', kind: 'service', x: 0, y: 0, w: 10, h: 10, ...more },
      { id: 'b', kind: 'service', x: 20, y: 0, w: 10, h: 10 },
    ],
  },
  edges,
});
opening('bare', two());
opening('version-0.1', {
  version: 2,
  root: {
    id: 'root',
    kind: 'system',
    name: 'Old',
    w: 1000,
    h: 600,
    kids: [
      { id: 'a', kind: 'service', name: 'A', x: 10, y: 10, w: 100, h: 80 },
      { id: 'b', kind: 'service', name: 'B', x: 300, y: 10, w: 100, h: 80, kids: [] },
    ],
  },
  edges: [{ id: 'e', from: 'a', to: 'b', heads: 'both' }],
});
opening(
  'drops-bad-arrows',
  two({}, [
    { id: '1', from: 'a', to: 'a' },
    { id: '2', from: 'a', to: 'x' },
    { id: '3', from: 'x', to: 'b' },
    { id: '4', from: 'a', to: 'b' },
  ]),
);
opening(
  'cleans-points',
  two({}, [
    { id: '1', from: 'a', to: 'b', via: [] },
    { id: '2', from: 'a', to: 'b', via: [[1, 2], [3]] },
    { id: '3', from: 'a', to: 'b', via: [[1, null]] },
    { id: '4', from: 'a', to: 'b', via: 'no' },
    { id: '5', from: 'a', to: 'b', via: [[1, 2]] },
    { id: '6', from: 'a', to: 'b', via: [['1', 2]] },
  ]),
);
opening(
  'same-arrow-id',
  two({}, [
    { id: '1', from: 'a', to: 'b' },
    { id: '1', from: 'b', to: 'a' },
  ]),
);
opening('nothing', null);
opening('no-root', { edges: [] });
opening('no-kids', { root: { id: 'r' } });
opening('no-size', two({ w: 0 }));
opening('negative-size', two({ h: -1 }));
opening('no-place', two({ x: null }));
opening('unnamed-no-size', two({ name: 'Lost', w: undefined }));
opening('same-id', two({ id: 'b' }));
opening('root-without-place', { root: { id: 'r', kind: 'system', kids: [] } });
opening('assets', { root: { id: 'r', kind: 'system', kids: [] }, assets: { p: { name: 'p', src: 'data:,' } } });

// ---------- questions ----------
const queries: unknown[] = [];
const conversions: unknown[] = [];
const ask = (name: string, data: DiagramData) => {
  const D = new Diagram(clone(data));
  const all = boxes(D.root);
  const sets = [1, 2, 3, 5].map((k) => r.some(all.slice(1), k).map((n) => n.id));
  queries.push({
    name,
    diagram: plain(D),
    edgesIn: all.map((n) => [n.id, D.edgesIn(n).map((e) => e.id)]).filter((q) => q[1].length),
    linksBetweenKids: all
      .map((n) => [n.id, D.linksBetweenKids(n).map(([a, b]) => [a.id, b.id])])
      .filter((q) => q[1].length),
    linksOf: all
      .map((n) => [n.id, linksOf(D, n).map((l) => [l.e.id, l.way, l.own.id, l.other.id])])
      .filter((q) => q[1].length),
    ends: D.edges.map((e) => [e.id, endsOf(e).tail, endsOf(e).head]),
    wayOf: sets.map((ids) => ({
      boxes: ids,
      ways: D.edges.map((e) => [e.id, wayOf(D, e, new Set(ids.map((i) => D.byId.get(i)!)))]),
    })),
    touching: sets.map((ids) => ({ boxes: ids, edges: D.touching(ids.map((i) => D.byId.get(i)!)).map((e) => e.id) })),
  });
  for (let i = 0; i < 12; i++) {
    const a = r.pick(all),
      b = r.pick(all),
      p: [number, number] = [r.num(-100, 1100), r.num(-100, 900)];
    conversions.push({ diagram: name, from: a.id, to: b.id, p, out: D.convert(p, a, b), shared: D.shared(a, b).id });
  }
};
ask('sample', sample());
ask('steered', steered());
for (let i = 0; i < 14; i++) ask('q' + i, random(r, { depth: 3, most: 4, arrows: 1, via: true }));
write('ops.json', {}, cases);
write('open.json', {}, open);
write('queries.json', { conversions }, queries);
