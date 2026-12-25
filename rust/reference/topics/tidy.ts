import { isLeaf } from '../../../src/library';
import { Diagram, type DiagramData } from '../../../src/model';
import { tidyOps } from '../../../src/tidy';
import { Rng, clone, encodeOps, write } from '../lib/common';
import { sample, sqlDiagram, steered } from '../lib/diagrams';
import { boxes, random } from '../lib/gen';

const r = new Rng('tidy');
const diagrams: Record<string, DiagramData> = { sample: sample(), sql: sqlDiagram(), steered: steered() };
const cases: unknown[] = [];
function add(name: string, p: string, ns: string[], partial: boolean) {
  const D = new Diagram(clone(diagrams[name]));
  const ops = tidyOps(
    D,
    D.byId.get(p)!,
    ns.map((i) => D.byId.get(i)!),
    partial,
  );
  cases.push({ name: `${name}-${p}${partial ? '-some' : ''}`, diagram: name, p, ns, partial, ops: encodeOps(ops) });
}
const level = (name: string, partials: number) => {
  for (const p of boxes(diagrams[name].root)) {
    const solid = p.kids.filter((k) => !isLeaf(k.kind)).map((k) => k.id);
    if (!solid.length) continue;
    add(name, p.id, solid, false);
    for (let i = 0; i < partials && solid.length > 2; i++)
      add(name, p.id, r.some(solid, r.int(2, solid.length - 1)), true);
  }
};
level('sample', 0);
level('sql', 0);
level('steered', 1);
for (const p of ['root', 'orders', 'ordersdb', 'checkout'])
  add(
    'sample',
    p,
    r.some(
      diagrams.sample.root.id === p
        ? diagrams.sample.root.kids.map((k) => k.id)
        : boxes(diagrams.sample.root)
            .find((b) => b.id === p)!
            .kids.filter((k) => !isLeaf(k.kind))
            .map((k) => k.id),
      3,
    ),
    true,
  );
for (let i = 0; i < 34; i++) {
  const name = 'r' + i;
  diagrams[name] = new Diagram(
    random(r, { depth: i % 4 ? 1 : 2, most: i % 9 === 0 ? 14 : 6, via: true, arrows: r.num(0.2, 1.4) }),
  ).toJSON() as DiagramData;
  level(name, i % 3 === 0 ? 1 : 0);
}
write('tidy.json', { diagrams }, cases);
