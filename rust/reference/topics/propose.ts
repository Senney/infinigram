import { Diagram, type DiagramData } from '../../../src/model';
import { propose, type Edit } from '../../../src/propose';
import { KIND_NAMES, labelOf } from '../../../src/kinds';
import { LIBRARY } from '../../../src/library';
import { Rng, clone, encodeOps, write } from '../lib/common';
import { sample, steered } from '../lib/diagrams';
import { box, boxes, random, rootOf, WORDS } from '../lib/gen';

const r = new Rng('propose');

/** A small diagram with something of every sort to change. */
function small(): DiagramData {
  const svc = box('svc', 'service', 'Billing service', 80, 120, 300, 240, {
    desc: 'Takes money',
    kids: [
      box('api', 'component', 'Billing API', 60, 120, 340, 260),
      box('worker', 'component', 'Retry worker', 560, 120, 340, 260),
      box('memo', 'note', 'Retries three times', 380, 520, 240, 180),
      box('scribble', 'ink', '', 80, 560, 160, 120, { pts: [0, 0, 500, 700, 1000, 100], sw: 4 }),
      box('caption', 'text', 'Money path', 700, 560, 220, 30, { fs: 22 }),
    ],
  });
  const col = (id: string, name: string, y: number) => box(id, 'column', name, 40, y, 920, 120, { desc: 'int' });
  const db = box('db', 'database', 'Billing database', 480, 120, 300, 240, {
    shape: 'cylinder',
    kids: [
      box('inv', 'table', 'invoices', 80, 140, 360, 320, {
        kids: [col('inv_id', 'id', 200), col('inv_total', 'total', 400), col('inv_at', 'sent_at', 600)],
      }),
      box('cus', 'table', 'customers', 560, 140, 360, 320, { kids: [col('cus_id', 'id', 200)] }),
    ],
  });
  const cls = box('cls', 'class', 'Invoice', 80, 460, 260, 220, {
    kids: [
      box('f1', 'field', 'total', 40, 120, 920, 80, { desc: 'Money' }),
      box('m1', 'method', 'send()', 40, 220, 920, 80, { kids: [box('st', 'step', 'render', 100, 200, 300, 200)] }),
      box('f2', 'field', 'sentAt', 40, 320, 920, 80),
    ],
  });
  const ext = box('ext', 'external', 'Card network', 860, 200, 180, 130);
  const empty = box('empty', 'service', 'Reports', 480, 460, 260, 200);
  const who = box('who', 'actor', 'Accountant', -120, 200, 100, 110, { shape: 'icon', icon: 'user' });
  return {
    root: rootOf([svc, db, cls, ext, empty, who], 'Billing'),
    edges: [
      { id: 'e1', from: 'api', to: 'worker', label: 'queues' },
      { id: 'e2', from: 'api', to: 'inv', label: 'writes' },
      { id: 'e3', from: 'svc', to: 'ext', label: 'charges', heads: 'both' },
      { id: 'e4', from: 'who', to: 'svc', label: '', heads: 'none' },
      { id: 'e5', from: 'inv_id', to: 'cus_id', label: '', tail: 'zero-many', head: 'one' },
    ],
  };
}

const diagrams: Record<string, DiagramData> = {
  small: new Diagram(small()).toJSON() as DiagramData,
  sample: sample(),
  steered: steered(),
  blank: { root: rootOf([], 'Blank'), edges: [], assets: {}, version: 3 },
};
diagrams.small = clone(diagrams.small);

const cases: unknown[] = [];
const IDS = Array.from({ length: 60 }, (_, i) => 'new' + (i + 1));
function add(name: string, diagram: string, edits: unknown[]) {
  const D = new Diagram(clone(diagrams[diagram]));
  const head = { name: `${cases.length}-${name}`, diagram, edits: clone(edits) };
  try {
    const p = propose(D, clone(edits) as Edit[], [...IDS]);
    cases.push({
      ...head,
      ops: encodeOps(p.ops),
      lines: p.lines,
      notes: p.notes,
      marks: [...p.marks],
      places: p.places,
      after: p.D.toJSON(),
    });
  } catch (err) {
    cases.push({ ...head, error: (err as Error).message });
  }
}
const s = (name: string, ...edits: unknown[]) => add(name, 'small', edits);
const to = (name: string, extra: object = {}) => ({ do: 'add', in: 'svc', name, ...extra });

// ---------- adding ----------
s('add-plain', to('Ledger'));
s('add-near', to('Ledger', { near: 'worker' }));
s('add-and-join', to('Ledger', { key: 'l', description: 'Keeps the books', code: 'post(entry)' }), {
  do: 'connect',
  from: '#api',
  to: '#l',
  label: 'posts',
});
for (const [, rows] of LIBRARY)
  for (const [type] of rows)
    s('type-' + type.toLowerCase().replace(/\W+/g, '-'), { do: 'add', in: '#empty', name: 'One ' + type, type });
for (const type of ['system', 'External system', 'boundary', ' Person ', 'state'])
  s('type-by-kind', { do: 'add', in: 'root', name: 'Kind ' + type, type });
s(
  'add-colour',
  to('Red one', { color: 'red' }),
  to('No colour', { type: 'Cache', color: 'none' }),
  to('Own icon', { icon: 'shield-check' }),
);
s('add-on-open-canvas', { do: 'add', in: 'root', name: 'Mail service', type: 'Service' });
s('add-to-blank-alone', { do: 'add', in: 'Reports', name: 'Scheduler' });
add('add-to-blank', 'blank', [{ do: 'add', in: 'root', name: 'First', type: 'Service' }]);
add('add-many-to-blank', 'blank', [
  { do: 'add', in: 'root', name: 'Web', type: 'Browser', key: 'w' },
  { do: 'add', in: 'root', name: 'API', type: 'Service', key: 'a' },
  { do: 'add', in: 'root', name: 'Store', type: 'Database', key: 'd' },
  { do: 'connect', from: 'w', to: 'a' },
  { do: 'connect', from: 'a', to: 'd', label: 'SQL' },
]);
s('add-column', { do: 'add', in: 'invoices', name: 'customer_id', description: 'int, FK' });
s('add-column-near', { do: 'add', in: 'invoices', name: 'currency', near: 'total' });
s(
  'add-field-and-method',
  { do: 'add', in: 'Invoice', name: 'currency', type: 'Field' },
  { do: 'add', in: 'Invoice', name: 'void()', type: 'Method' },
);
s(
  'add-new-table',
  { do: 'add', in: 'db', name: 'payments', key: 'p', type: 'Table' },
  ...['id', 'invoice_id', 'amount', 'at'].map((n) => ({ do: 'add', in: 'p', name: n })),
);
s(
  'add-new-class',
  { do: 'add', in: 'root', name: 'Receipt', key: 'c', type: 'Class' },
  { do: 'add', in: 'c', name: 'number' },
  { do: 'add', in: 'c', name: 'print()' },
);
s('add-new-table-without-rows', { do: 'add', in: 'db', name: 'audit', type: 'Table' });
for (const n of [3, 6, 12, 24]) s(`add-until-full-${n}`, ...Array.from({ length: n }, (_, i) => to('Extra ' + i)));
s('add-into-a-row', { do: 'add', in: 'total', name: 'validate' });
s(
  'add-nested',
  to('Inner', { key: 'in', type: 'Component' }),
  { do: 'add', in: 'in', name: 'Deeper', key: 'dp' },
  { do: 'add', in: 'dp', name: 'Deepest' },
  { do: 'connect', from: 'dp', to: 'worker' },
);
s('add-long-name', to('x'.repeat(2100), { description: 'd'.repeat(4100) }));
s('add-note-and-group', to('Watch this', { type: 'Sticky note' }), to('Zone', { type: 'Boundary' }), {
  do: 'add',
  in: 'root',
  name: 'Zone two',
  type: 'Boundary',
});
s('add-icon-shape', { do: 'add', in: 'root', name: 'Customer', type: 'User', near: 'Accountant' });

// ---------- setting ----------
s('set-name', { do: 'set', box: 'Billing API', name: 'Payments API' });
s('set-same-name', { do: 'set', box: 'api', name: 'Billing API' });
s('set-text', { do: 'set', box: 'svc', description: 'New words', code: 'x = 1' });
s('set-type', { do: 'set', box: 'svc', type: 'Database' }, { do: 'set', box: 'ext', type: 'Service' });
s('set-type-shaped', { do: 'set', box: 'who', type: 'Queue' }, { do: 'set', box: 'db', type: 'Box' });
s('set-type-note', { do: 'set', box: 'memo', type: 'Sticky note' });
s('set-note', { do: 'set', box: 'memo', name: 'Retries five times', color: 'blue' });
s(
  'set-colour-and-icon',
  { do: 'set', box: 'svc', color: 'teal', icon: 'zap' },
  { do: 'set', box: 'who', icon: '' },
  { do: 'set', box: 'db', color: 'none' },
);
s('set-root', { do: 'set', box: 'root', name: 'Money', description: 'All of it' });
s('set-empty-code', { do: 'set', box: 'svc', code: '' });

// ---------- moving ----------
s('move-in', { do: 'move', box: 'ext', in: 'svc' });
s('move-out', { do: 'move', box: 'worker', in: 'root' });
s('move-near', { do: 'move', box: 'worker', in: 'svc', near: 'api' });
s('move-nowhere', { do: 'move', box: 'worker', in: 'svc' });
s('move-row', { do: 'move', box: 'total', in: 'customers' });
s('move-row-near', { do: 'move', box: 'total', in: 'customers', near: 'cus_id' });
s('move-drops-arrow', { do: 'move', box: 'api', in: 'worker' }, { do: 'move', box: 'worker', in: 'ext' });
s('move-into-its-arrow-end', { do: 'move', box: 'ext', in: 'svc' }, { do: 'move', box: 'who', in: 'svc' });
s(
  'move-note-ink-text',
  { do: 'move', box: 'memo', in: 'db' },
  { do: 'move', box: 'scribble', in: 'root' },
  { do: 'move', box: 'caption', in: 'empty' },
);
s('move-new', { do: 'add', in: 'root', name: 'Temp', key: 't' }, { do: 'move', box: 't', in: 'svc' });

// ---------- arrows ----------
s('connect', { do: 'connect', from: 'worker', to: 'ext', label: 'retries', dashed: true });
s(
  'connect-ends',
  { do: 'connect', from: 'customers', to: 'invoices', head: 'many' },
  { do: 'connect', from: 'invoices', to: 'customers', tail: 'zero-one' },
);
s('connect-second-label', { do: 'connect', from: 'api', to: 'worker', label: 'also' });
s('connect-after-delete', { do: 'delete', arrow: 'e1' }, { do: 'connect', from: 'api', to: 'worker', label: 'queues' });
s('connect-path-point', {
  do: 'connect',
  from: 'who',
  to: 'ext',
  path: [
    { x: 300, y: 40 },
    { x: 900, y: 40 },
  ],
});
for (const side of ['above', 'below', 'left', 'right'])
  s('connect-beside-' + side, { do: 'connect', from: 'who', to: 'ext', path: [{ beside: 'db', side }] });
s('connect-beside-inner', {
  do: 'connect',
  from: 'worker',
  to: 'ext',
  path: [
    { beside: 'db', side: 'above' },
    { beside: 'Billing API', side: 'below' },
  ],
});
s('connect-path-behind', { do: 'connect', from: 'who', to: 'ext', path: [{ x: 630, y: 240 }] });
s('connect-empty-path', { do: 'connect', from: 'who', to: 'ext', path: [] });
s('set-arrow-label', { do: 'set_arrow', arrow: 'e1', label: 'sends', dashed: true });
s('set-arrow-solid', { do: 'set_arrow', arrow: '#e1', dashed: false });
s(
  'set-arrow-head',
  { do: 'set_arrow', arrow: 'e3', head: 'triangle' },
  { do: 'set_arrow', arrow: 'e4', tail: 'diamond' },
);
s('set-arrow-path', { do: 'set_arrow', arrow: 'e3', path: [{ x: 700, y: 30 }] });
add('set-arrow-clear-path', 'steered', [
  { do: 'set_arrow', arrow: 'v1', path: [] },
  { do: 'set_arrow', arrow: 'v2', path: [{ beside: 'web', side: 'left' }] },
]);
s(
  'set-arrow-twice',
  { do: 'set_arrow', arrow: 'e3', path: [{ x: 1, y: 1 }] },
  { do: 'set_arrow', arrow: 'e3', path: [], label: 'x' },
);
s('path-then-delete', { do: 'connect', from: 'who', to: 'ext', path: [{ x: 1, y: 1 }] }, { do: 'delete', box: 'ext' });

// ---------- deleting and tidying ----------
s('delete-box', { do: 'delete', box: 'svc' });
s('delete-leaf', { do: 'delete', box: 'memo' });
s('delete-arrow', { do: 'delete', arrow: 'e3' });
s('delete-inner-then-outer', { do: 'delete', box: 'api' }, { do: 'delete', box: 'svc' });
s('delete-after-moving-out', { do: 'move', box: 'worker', in: 'root' }, { do: 'delete', box: 'svc' });
for (const p of ['root', 'svc', 'db', 'invoices', 'Invoice', 'empty'])
  s('tidy-' + p.toLowerCase(), { do: 'tidy', in: p });
s('tidy-with-new', { do: 'add', in: 'svc', name: 'Third' }, { do: 'tidy', in: 'svc' }, { do: 'delete', box: 'memo' });
s('tidy-after-delete', { do: 'delete', box: 'db' }, { do: 'tidy', in: 'root' });
for (const p of ['root', 'orders', 'ordersdb', 't_orders', 'OrderService'])
  add('tidy-sample-' + p, 'sample', [{ do: 'tidy', in: p }]);
add('sample-add-cache', 'sample', [
  { do: 'add', in: 'Orders service', name: 'Price cache', key: 'c', type: 'Cache', near: 'Checkout' },
  { do: 'connect', from: 'Checkout', to: 'c', label: 'reads' },
]);
add('sample-add-across', 'sample', [
  { do: 'add', in: 'root', name: 'Search service', key: 's', type: 'Service' },
  { do: 'connect', from: 's', to: 'catdb' },
  { do: 'connect', from: 'web', to: 's', label: 'queries', path: [{ beside: 'orders', side: 'above' }] },
]);

// ---------- everything that is refused ----------
add('no-changes', 'small', []);
const bad: [string, ...unknown[]][] = [
  ['no-such-type', to('x', { type: 'Flux capacitor' })],
  ['type-text', to('x', { type: 'Text' })],
  ['type-ink', to('x', { type: 'ink' })],
  ['no-such-colour', to('x', { color: 'mauve' })],
  ['no-such-icon', to('x', { icon: 'nope-nope' })],
  ['icon-like-object-key', to('x', { icon: 'toString' })],
  ['no-such-end', { do: 'connect', from: 'api', to: 'ext', head: 'spike' }],
  ['no-such-end-on-set', { do: 'set_arrow', arrow: 'e1', tail: 'spike' }],
  ['used-after-delete', { do: 'delete', box: 'svc' }, { do: 'set', box: 'api', name: 'x' }],
  ['in-a-note', { do: 'add', in: 'memo', name: 'x' }],
  ['in-text', { do: 'add', in: 'caption', name: 'x' }],
  ['in-ink', { do: 'add', in: 'scribble', name: 'x' }],
  ['near-elsewhere', to('x', { near: 'ext' })],
  ['near-itself', { do: 'move', box: 'worker', in: 'svc', near: 'worker' }],
  ['nameless', { do: 'add', in: 'svc', name: '   ' }],
  ['name-missing', { do: 'add', in: 'svc' }],
  ['same-key', to('a', { key: 'k' }), to('b', { key: 'k' })],
  ['set-ink', { do: 'set', box: 'scribble', name: 'x' }],
  ['set-caption', { do: 'set', box: 'caption', name: 'x' }],
  ['empty-name', { do: 'set', box: 'svc', name: '  ' }],
  ['root-type', { do: 'set', box: 'root', type: 'Service' }],
  ['box-to-note', { do: 'set', box: 'svc', type: 'Sticky note' }],
  ['note-to-box', { do: 'set', box: 'memo', type: 'Service' }],
  ['nothing-to-set', { do: 'set', box: 'svc' }],
  ['inside-itself', { do: 'move', box: 'svc', in: 'api' }],
  ['move-root', { do: 'move', box: 'root', in: 'svc' }],
  ['move-into-note', { do: 'move', box: 'api', in: 'memo' }],
  ['join-to-holder', { do: 'connect', from: 'svc', to: 'api' }],
  ['join-to-self', { do: 'connect', from: 'api', to: 'api' }],
  ['arrow-twice', { do: 'connect', from: 'api', to: 'worker', label: 'queues' }],
  ['nothing-on-arrow', { do: 'set_arrow', arrow: 'e1' }],
  ['no-such-arrow', { do: 'set_arrow', arrow: 'e99', label: 'x' }],
  ['delete-nothing', { do: 'delete' }],
  ['delete-both', { do: 'delete', box: 'svc', arrow: 'e1' }],
  ['delete-root', { do: 'delete', box: 'root' }],
  ['delete-with-new', to('x'), { do: 'delete', box: 'svc' }],
  ['not-a-change', { do: 'explode' }],
  ['bad-point', { do: 'connect', from: 'who', to: 'ext', path: [{ x: 1 }] }],
  ['beside-outside', { do: 'connect', from: 'api', to: 'worker', path: [{ beside: 'ext', side: 'above' }] }],
  ['beside-the-holder', { do: 'connect', from: 'api', to: 'worker', path: [{ beside: 'svc', side: 'above' }] }],
  ['bad-side', { do: 'connect', from: 'who', to: 'ext', path: [{ beside: 'db', side: 'behind' }] }],
  ['no-such-box', { do: 'add', in: 'Nowhere', name: 'x' }],
  ['no-such-id', { do: 'set', box: '#zzz', name: 'x' }],
  ['two-of-a-name', { do: 'set', box: 'id', name: 'x' }],
  ['error-is-second', to('fine'), { do: 'set', box: 'Nowhere', name: 'x' }],
];
for (const [name, ...edits] of bad) s(name, ...edits);

// ---------- made up at random ----------
const types = [...LIBRARY.flatMap(([, rows]) => rows.map((x) => x[0])), ...KIND_NAMES.map(labelOf), 'nonsense'];
for (let i = 0; i < 12; i++)
  diagrams['r' + i] = clone(new Diagram(random(r, { depth: 2, most: 5, arrows: 0.7 })).toJSON()) as DiagramData;
for (let i = 0; i < 110; i++) {
  const name = i % 8 === 0 ? 'sample' : 'r' + r.int(0, 11),
    all = boxes(diagrams[name].root),
    arrows = diagrams[name].edges!;
  const any = () => '#' + r.pick(all).id;
  let keys = 0;
  const edits = Array.from({ length: r.int(1, 7) }, () => {
    const what = r.pick(['add', 'add', 'add', 'set', 'move', 'connect', 'connect', 'set_arrow', 'delete', 'tidy']);
    if (what === 'add') {
      const e: Record<string, unknown> = {
        do: 'add',
        in: keys && r.chance(0.2) ? 'k' + r.int(1, keys) : any(),
        name: `${r.pick(WORDS)} ${r.int(1, 99)}`,
      };
      if (r.chance(0.5)) e.key = 'k' + ++keys;
      if (r.chance(0.4)) e.type = r.pick(types.slice(0, -1));
      return e;
    }
    if (what === 'set') return { do: 'set', box: any(), [r.pick(['name', 'description', 'code'])]: r.pick(WORDS) };
    if (what === 'move') return { do: 'move', box: any(), in: any() };
    if (what === 'connect')
      return {
        do: 'connect',
        from: keys && r.chance(0.4) ? 'k' + r.int(1, keys) : any(),
        to: any(),
        label: r.pick(['', 'uses']),
        ...(r.chance(0.3) ? { path: [{ x: r.int(0, 1000), y: r.int(0, 700) }] } : {}),
      };
    if (what === 'set_arrow' && arrows.length)
      return { do: 'set_arrow', arrow: r.pick(arrows).id, label: r.pick(WORDS) };
    if (what === 'delete')
      return r.chance(0.7) || !arrows.length
        ? { do: 'delete', box: any() }
        : { do: 'delete', arrow: r.pick(arrows).id };
    return { do: 'tidy', in: any() };
  });
  add('random', name, edits);
}

// Each message in propose.ts has to have come up.
const said = cases.map((c) => (c as { error?: string }).error ?? '').join('\n');
for (const part of [
  'There are no changes in that.',
  'is not a type of box',
  'is not a colour',
  'There is no icon',
  'is not an arrow end',
  'is being deleted',
  'which cannot hold boxes',
  'so nothing in there can go next to it',
  'Every new box needs a name',
  'Two new boxes have the key',
  'cannot be changed this way',
  'A name cannot be empty',
  'cannot become a',
  'Nothing to change on',
  'cannot go inside itself',
  'because one holds the other',
  'already has that arrow',
  'Nothing to change on that arrow',
  'Delete needs either',
  'The outermost box cannot be deleted',
  'this same suggestion adds',
  'is not a kind of change',
  'either x and y, or beside and side',
  'which holds both ends of the arrow',
  'is not a side',
])
  if (!said.includes(part)) throw new Error('No case gives the message: ' + part);
const lines = cases.flatMap((c) => (c as { lines?: string[]; notes?: string[] }).lines ?? []);
if (!lines.some((l) => l.startsWith('Rearrange'))) throw new Error('No case makes room by rearranging.');
if (!cases.some((c) => (c as { notes?: string[] }).notes?.length)) throw new Error('No case has a note.');
write('propose.json', { ids: IDS, diagrams }, cases);
