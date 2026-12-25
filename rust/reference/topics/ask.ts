import { arrowLine, find, label, locate, locateArrow, outline, pathOf, read, tag } from '../../../src/ask';
import { Diagram, type Box, type DiagramData, type Op } from '../../../src/model';
import { Rng, clone, encodeOps, write } from '../lib/common';
import { awkward, crowded, sample, sqlDiagram, steered } from '../lib/diagrams';
import { boxes } from '../lib/gen';

const r = new Rng('ask');
const diagrams: Record<string, DiagramData> = {
  sample: sample(),
  sql: sqlDiagram(),
  steered: steered(),
  crowded: crowded(),
  awkward: awkward(),
};
const cases: unknown[] = [];

type Fn = 'outline' | 'find' | 'locate' | 'locateArrow' | 'read' | 'tag' | 'pathOf' | 'label' | 'arrowLine';
function add(diagram: string, fn: Fn, args: unknown[], ops?: Op[]) {
  const sent = ops && encodeOps(ops);
  const D = new Diagram(clone(diagrams[diagram]));
  if (ops) D.apply(clone(ops));
  const box = (id: unknown) => D.byId.get(id as string) as Box;
  let result: string | undefined, error: string | undefined;
  try {
    const [a, b] = args as [string, string];
    result =
      fn === 'outline'
        ? outline(D, box(a), args[1] as number | undefined)
        : fn === 'find'
          ? find(D, a, b)
          : fn === 'locate'
            ? locate(D, a).id
            : fn === 'locateArrow'
              ? locateArrow(D, a).id
              : fn === 'read'
                ? read(D, box(a))
                : fn === 'tag'
                  ? tag(box(a))
                  : fn === 'label'
                    ? label(box(a))
                    : fn === 'pathOf'
                      ? pathOf(D, box(a))
                      : arrowLine(D, D.edgeById.get(a)!);
  } catch (err) {
    error = (err as Error).message;
  }
  cases.push({
    name: `${cases.length}-${diagram}-${fn}`,
    diagram,
    ...(sent ? { ops: sent } : {}),
    fn,
    args,
    ...(error === undefined ? { result } : { error }),
  });
}

for (const depth of [0, 1, 2, 3, 6]) add('sample', 'outline', ['root', depth]);
add('sample', 'outline', ['root']);
for (const id of ['orders', 'ordersdb', 'checkout', 'OrderService', 's22', 's21', 'st1', 'events'])
  for (const depth of [1, 3])
    if (boxes(diagrams.sample.root).some((b) => b.id === id)) add('sample', 'outline', [id, depth]);
for (const [d, data] of Object.entries(diagrams)) {
  const all = boxes(data.root);
  if (d !== 'sample') {
    add(d, 'outline', ['root', 2]);
    add(d, 'outline', ['root', 6]);
  }
  for (const b of [all[0], ...r.some(all.slice(1), d === 'crowded' ? 4 : 14)]) {
    add(d, 'read', [b.id]);
    add(d, 'tag', [b.id]);
    add(d, 'pathOf', [b.id]);
  }
  for (const e of r.some(data.edges ?? [], d === 'crowded' ? 3 : 10)) add(d, 'arrowLine', [e.id]);
}
for (const id of ['orders', 'checkout', 'ordersdb']) add('sample', 'read', [id]);
for (const id of ['long', 'blank', 'ink', 'note', 'text', 'emoji', 'dup2']) {
  add('awkward', 'label', [id]);
  add('awkward', 'read', [id]);
}
add('awkward', 'outline', ['long', 2]);
add('crowded', 'read', ['s0']);

const refs: [string, string][] = [
  ['sample', '#orders'],
  ['sample', '  #orders  '],
  ['sample', '#nope'],
  ['sample', 'orders service'],
  ['sample', 'ORDERS SERVICE'],
  ['sample', 'orders'],
  ['sample', 'Orders service / Checkout'],
  ['sample', 'Online shop / Orders service / Checkout'],
  ['sample', 'shop / Orders service'],
  ['sample', 'Orders database / orders'],
  ['sample', 'Checkout / Cart'],
  ['sample', 'Wrong / Cart'],
  ['sample', 'nope'],
  ['sample', 'root'],
  ['sample', 'id'],
  ['sample', 'sku'],
  ['sample', 'checkout'],
  ['sample', ''],
  ['awkward', 'Twin'],
  ['awkward', 'twin / twin'],
  ['awkward', 'Same'],
  ['awkward', 'Drawing'],
  ['awkward', 'Unnamed'],
  ['awkward', 'a / b'],
  ['awkward', 'x'.repeat(200)],
  ['awkward', 'jobs 🚀 ünïcode ünïcode ß i̇stanbul'],
  ['sql', 'orders / customer_id'],
  ['sql', 'status'],
  ['sql', 'paid'],
];
for (const [d, ref] of refs) add(d, 'locate', [ref]);
for (const ref of ['e3', '#e3', ' e3 ', 'e999', 'nothing like an arrow '.repeat(10)])
  add('sample', 'locateArrow', [ref]);

for (const text of ['checkout', 'Order', 'orders', 'id', 'a', '', '  SKU ', 'zzzz', 'card', 'react', 'paid', 'outbox'])
  add('sample', 'find', [text, '']);
for (const type of [
  'table',
  'Table',
  'service',
  'column',
  'External system',
  'person',
  'Sticky note',
  'note',
  'nonsense',
  ' STEP ',
])
  add('sample', 'find', ['', type]);
add('sample', 'find', ['order', 'class']);
add('sql', 'find', ['id', 'column']);
add('sql', 'find', ['new', '']);
add('crowded', 'find', ['part', '']);
add('crowded', 'find', ['handler', 'component']);
for (const t of ['twin', 'name', 'é', 'println', 'spread over', '🚀']) add('awkward', 'find', [t, '']);

// After changes, boxes are listed in the order they arrived, not the order they are in.
const moved: Op[] = [
  { t: 'mv', id: 'checkout', p: 'pay' },
  {
    t: 'add',
    p: 'root',
    i: 0,
    n: { id: 'late', kind: 'component', name: 'Checkout', desc: '', code: '', x: 10, y: 10, w: 100, h: 80, kids: [] },
  },
];
add('sample', 'find', ['checkout', ''], moved);
add('sample', 'locate', ['Checkout'], moved);
add('sample', 'outline', ['root', 2], moved);
add('sample', 'read', ['pay'], moved);
write('ask.json', { diagrams }, cases);
