import { arrange, type Item } from '../../../src/layout';
import { Rng, write } from '../lib/common';

declare global {
  // Filled by the stand-in for dagre that record.mjs puts between layout.ts and the package.
  var __dagre: unknown[];
}
const r = new Rng('layout');

function make(i: number) {
  const n = i < 12 ? i + 1 : i % 9 === 0 ? r.int(30, 60) : r.int(2, 24),
    same = r.chance(0.25),
    round = r.chance(0.3);
  const size = () => (round ? r.int(4, 30) * 10 : r.num(20, 340));
  const w0 = size(),
    h0 = size() * 0.7;
  const items: Item[] = Array.from({ length: n }, (_, j) => ({
    id: 'n' + j,
    w: same ? w0 : size(),
    h: same ? h0 : size() * 0.75,
  }));
  const id = () => items[r.int(0, n - 1)].id;
  const links: [string, string][] = [];
  const kind = r.pick(['none', 'chain', 'tree', 'random', 'random', 'cycle', 'dense', 'parts', 'star']);
  if (kind === 'chain' || kind === 'cycle') {
    for (let j = 1; j < n; j++) if (r.chance(0.92)) links.push([items[j - 1].id, items[j].id]);
    if (kind === 'cycle' && n > 2) links.push([items[n - 1].id, items[0].id]);
  }
  if (kind === 'tree') for (let j = 1; j < n; j++) links.push([items[r.int(0, j - 1)].id, items[j].id]);
  if (kind === 'star')
    for (let j = 1; j < n; j++) links.push(r.chance(0.5) ? [items[0].id, items[j].id] : [items[j].id, items[0].id]);
  if (kind === 'random' || kind === 'dense')
    for (let j = kind === 'dense' ? n * 2 : r.int(1, n); j > 0; j--) links.push([id(), id()]);
  if (kind === 'parts') for (let j = 1; j < n; j++) if (j % 4) links.push([items[j - 1].id, items[j].id]);
  // Repeats, both ways round, a box joined to itself, and an end that is not there.
  if (links.length && r.chance(0.3)) links.push(r.pick(links));
  if (links.length && r.chance(0.2)) {
    const [a, b] = r.pick(links);
    links.push([b, a]);
  }
  if (r.chance(0.15)) {
    const a = id();
    links.splice(r.int(0, links.length), 0, [a, a]);
  }
  if (r.chance(0.08)) links.push([id(), 'gone']);
  return { kind, items, links };
}

const cases: unknown[] = [],
  graphs: unknown[] = [];
for (let i = 0; i < 230; i++) {
  const { kind, items, links } = make(i);
  const aspect = i % 5 === 0 ? undefined : r.pick([0.4, 1, 1.4, 1.5, 2.2, 4, r.num(0.2, 5)]),
    across = r.chance(0.25);
  globalThis.__dagre = [];
  const p = arrange(items, links, aspect, across);
  const name = `${i}-${kind}-${items.length}`;
  cases.push({
    name,
    items,
    links,
    aspect: aspect ?? null,
    across,
    at: items.map((q) => [q.id, p.at.get(q.id)!.x, p.at.get(q.id)!.y]),
    w: p.w,
    h: p.h,
  });
  if (graphs.length < 140)
    globalThis.__dagre.forEach((g, k) => {
      if (graphs.length < 140 && (k === 0 || i % 3 === 0)) graphs.push({ name: `${name}-${k}`, ...(g as object) });
    });
}
cases.push({ name: 'empty', items: [], links: [], aspect: null, across: false, at: [], w: 0, h: 0 });
write('layout.json', {}, cases);
write('dagre.json', {}, graphs);
