// Which views are drawn. Each is a diagram, a window, and how to get the camera there.
import { isLeaf } from '../../../src/library';
import { Diagram, type DiagramData } from '../../../src/model';
import { propose, type Edit } from '../../../src/propose';
import { clone } from '../lib/common';
import { sample, sqlDiagram, steered } from '../lib/diagrams';
import { boxes } from '../lib/gen';
import { arrows, contents, deep, far, kinds, labels, mixed, shapes, thousands } from './diagrams';

export type Step =
  | { go: string }
  | { zoomAt: [number, number, number] }
  | { zoomBox: [string, number] }
  | { openBox: [string, number] }
  | { pan: [number, number] };
export interface Spec {
  name: string;
  diagram: string;
  W?: number;
  H?: number;
  theme?: 'light' | 'dark';
  inset?: number;
  readOnly?: boolean;
  steps?: Step[];
  selected?: string[];
  edge?: string;
  marks?: [string, string][];
  /** Leave out the arrow paths, to keep the file small. */
  brief?: boolean;
}

export const diagrams: Record<string, DiagramData> = {
  sample: sample(),
  sql: sqlDiagram(),
  steered: steered(),
  kinds: kinds(),
  shapes: shapes(),
  arrows: arrows(),
  labels: labels(),
  contents: contents(),
  deep: deep(),
  far: far(),
  thousands: thousands(),
  mixed1: mixed('mixed1'),
  mixed2: mixed('mixed2', true),
  mixed3: mixed('mixed3', true),
  blank: clone(
    new Diagram({
      root: { id: 'root', kind: 'system', name: 'Blank', desc: '', code: '', x: 0, y: 0, w: 1000, h: 780, kids: [] },
    }).toJSON(),
  ),
};

export const views: Spec[] = [];
const add = (name: string, diagram: string, more: Omit<Spec, 'name' | 'diagram'> = {}) =>
  views.push({ name, diagram, ...more });
const themes = ['light', 'dark'] as const;

// The sample: the top, every box with something in it, and on the way in.
for (const theme of themes) add('sample-root-' + theme, 'sample', { theme });
add('sample-root-panel', 'sample', { inset: 236 });
{
  const holders = boxes(diagrams.sample.root).filter(
    (n) => n.id !== 'root' && !isLeaf(n.kind) && (n.kids.length || n.code),
  );
  holders.forEach((n, i) =>
    add('sample-in-' + n.id, 'sample', { steps: [{ go: n.id }], theme: i % 5 === 4 ? 'dark' : 'light' }),
  );
}
for (const [id, list] of [
  ['orders', [260, 300, 335, 380, 415, 600]],
  ['ordersdb', [270, 340, 410]],
  ['web', [300, 360]],
  ['events', [280, 340, 400]],
] as [string, number[]][])
  for (const m of list) add(`sample-fade-${id}-${m}`, 'sample', { steps: [{ openBox: [id, m] }] });
for (const w of [135, 155, 175]) add('sample-fade-table-' + w, 'sample', { steps: [{ openBox: ['t_orders', w] }] });
for (const w of [170, 190, 208]) add('sample-fade-class-' + w, 'sample', { steps: [{ openBox: ['OrderService', w] }] });
for (const z of [0.4, 1.7, 3.2, 6]) add('sample-zoom-' + z, 'sample', { steps: [{ zoomBox: ['checkout', z] }] });
add('sample-pan', 'sample', { steps: [{ pan: [-420, 180] }] });
add('sample-narrow', 'sample', { W: 420, H: 740 });
add('sample-narrow-orders', 'sample', { W: 420, H: 740, steps: [{ go: 'orders' }] });
add('sample-tiny-window', 'sample', { W: 300, H: 200 });
add('sample-large-window', 'sample', { W: 1920, H: 1080, steps: [{ go: 'orders' }] });
add('sample-odd-window', 'sample', { W: 1001, H: 667 });

// Selections light up what comes in and goes out, and give labels of what is selected first pick.
for (const id of ['orders', 'pay', 'ordersdb', 'web'])
  for (const theme of themes) add(`sample-selected-${id}-${theme}`, 'sample', { theme, selected: [id] });
add('sample-selected-two', 'sample', { selected: ['orders', 'pay'] });
add('sample-selected-inner', 'sample', { steps: [{ go: 'orders' }], selected: ['checkout'] });
add('sample-selected-arrow', 'sample', { steps: [{ go: 'checkout' }], edge: 'e3' });
add('sample-selected-arrow-top', 'sample', {
  edge: diagrams.sample.edges!.find((e) => e.from === 'web' || e.to === 'web')!.id,
});

add('steered-root', 'steered', {});
add('steered-root-dark', 'steered', { theme: 'dark' });
for (const e of ['v1', 'v2', 'v3']) add('steered-selected-' + e, 'steered', { edge: e });
add('steered-selected-v4', 'steered', { steps: [{ go: 'orders' }], edge: 'v4' });
add('steered-selected-v6', 'steered', { steps: [{ go: 'checkout' }], edge: 'v6' });
add('steered-orders-v5', 'steered', { steps: [{ openBox: ['orders', 700] }], edge: 'v5' });

add('sql-root', 'sql', {});
add('sql-database', 'sql', { steps: [{ go: diagrams.sql.root.kids[1].id }] });
add('sql-database-dark', 'sql', { theme: 'dark', steps: [{ go: diagrams.sql.root.kids[1].id }] });
{
  const db = diagrams.sql.root.kids[1],
    orders = db.kids.find((t) => t.name === 'orders')!,
    status = orders.kids.find((c) => c.name === 'status')!;
  add('sql-table', 'sql', { steps: [{ go: orders.id }] });
  add('sql-column-values', 'sql', { steps: [{ go: status.id }] });
  add('sql-selected-table', 'sql', { steps: [{ go: db.id }], selected: [orders.id] });
}

add('kinds-fit', 'kinds', { W: 1600, H: 1100 });
add('kinds-fit-dark', 'kinds', { W: 1600, H: 1100, theme: 'dark' });
add('kinds-open', 'kinds', { W: 2600, H: 1900 });
add('kinds-open-dark', 'kinds', { W: 2600, H: 1900, theme: 'dark' });
add('kinds-small', 'kinds', { W: 800, H: 600 });
for (const id of ['k_class', 'k_table', 'k_service', 'k_group', 'k_external'])
  add('kinds-in-' + id, 'kinds', { steps: [{ go: id }] });

// Every shape closed, half open, a little further and open, with the gallery kept in the middle.
const scale: [string, number][] = [
  ['closed', 200],
  ['half', 335],
  ['past-half', 365],
  ['open', 460],
];
for (const [state, m] of scale) {
  const steps: Step[] = [{ openBox: ['sh_ellipse', m] }, { pan: [(-125 * m) / 200, (-100 * m) / 200] }];
  for (const theme of themes) add(`shapes-${state}-${theme}`, 'shapes', { W: 2400, H: 1400, theme, steps });
}
add('shapes-small', 'shapes', { W: 800, H: 600 });
add('shapes-tiny', 'shapes', { W: 420, H: 300 });
add('shapes-plain', 'shapes', { W: 1200, H: 700, steps: [{ openBox: ['shp_hexagon', 230] }] });
add('shapes-selected', 'shapes', { selected: ['sh_diamond'] });

add('arrows-ends', 'arrows', { W: 1280, H: 900 });
add('arrows-ends-dark', 'arrows', { W: 1280, H: 900, theme: 'dark' });
add('arrows-ends-close', 'arrows', { steps: [{ zoomBox: ['ar1', 3.5] }] });
add('arrows-ends-far', 'arrows', { W: 500, H: 400 });
add('arrows-selected', 'arrows', { W: 1280, H: 900, selected: ['al1', 'br3', 'bl5'] });
add('arrows-selected-edge', 'arrows', { W: 1280, H: 900, edge: 'h6' });

add('labels-crowded', 'labels', {});
add('labels-crowded-large', 'labels', { W: 1920, H: 1080 });
add('labels-crowded-small', 'labels', { W: 800, H: 600 });
add('labels-zoomed', 'labels', { steps: [{ zoomBox: ['hub', 2.4] }] });
add('labels-upright', 'labels', { steps: [{ zoomBox: ['top2', 2] }] });
add('labels-selected', 'labels', { selected: ['west'] });
add('labels-selected-arrow', 'labels', { edge: 'short' });

add('contents-fit', 'contents', { W: 1600, H: 1200 });
add('contents-fit-dark', 'contents', { W: 1600, H: 1200, theme: 'dark' });
add('contents-open', 'contents', { W: 2800, H: 2200 });
add('contents-read-only', 'contents', { W: 1600, H: 1200, readOnly: true });
for (const id of ['code', 'codeShort', 'empty', 'group', 'deepGroup', 'rows', 'pic', 'c_dark', 'c_red'])
  add('contents-in-' + id, 'contents', {
    steps: [{ go: id }],
    theme: id === 'code' || id === 'c_dark' ? 'dark' : 'light',
  });
add('contents-code-half', 'contents', { steps: [{ openBox: ['code', 340] }] });
add('contents-empty-hint-fading', 'contents', { steps: [{ openBox: ['empty', 400] }] });

add('blank', 'blank', {});
add('blank-read-only', 'blank', { readOnly: true, theme: 'dark' });

for (const i of [1, 2, 3, 10, 59, 60, 119, 120])
  add('deep-' + i, 'deep', { steps: [{ go: 'd' + i }], theme: i % 2 ? 'light' : 'dark' });
add('deep-root', 'deep', {});
add('deep-fading-100', 'deep', { steps: [{ openBox: ['d100', 320] }] });
add('deep-selected-60', 'deep', { steps: [{ go: 'd60' }], selected: ['d61'] });
add('deep-zoomed-far-in', 'deep', { steps: [{ go: 'd90' }, { zoomBox: ['d92', 2] }, { zoomBox: ['d94', 3] }] });

add('far-root', 'far', {});
for (const id of ['f1', 'f2', 'f3', 'f4', 'f5']) add('far-in-' + id, 'far', { steps: [{ go: id }] });
add('far-zoomed', 'far', { steps: [{ go: 'f1' }, { zoomAt: [640, 400, 0.02] }] });

for (const d of ['mixed1', 'mixed2', 'mixed3']) {
  add(d + '-root', d, {});
  add(d + '-root-dark', d, { theme: 'dark' });
  const holders = boxes(diagrams[d].root).filter((n) => n.id !== 'root' && n.kids.length > 1);
  holders.slice(0, 2).forEach((n) => add(`${d}-in-${n.id}`, d, { steps: [{ go: n.id }] }));
  add(d + '-zoomed', d, { steps: [{ zoomAt: [500, 350, 2.3] }] });
  const e = diagrams[d].edges!.find((q) => q.via);
  if (e) add(d + '-selected-steered', d, { edge: e.id });
}

add('thousands-fit', 'thousands', { W: 1920, H: 1080, brief: true });

// Suggestions, drawn as the app shows them while they wait: the diagram with the changes, and the marks.
function suggestion(name: string, base: string, edits: Edit[], more: Omit<Spec, 'name' | 'diagram'>[] = [{}]) {
  const p = propose(
    new Diagram(clone(diagrams[base])),
    edits,
    Array.from({ length: 40 }, (_, i) => 'new' + (i + 1)),
  );
  diagrams['suggest-' + name] = clone(p.D.toJSON());
  more.forEach((m, i) => add(`suggest-${name}-${i}`, 'suggest-' + name, { marks: [...p.marks], ...m }));
}
suggestion(
  'add',
  'sample',
  [
    { do: 'add', in: 'Orders service', name: 'Price cache', key: 'c', type: 'Cache', near: 'Checkout' },
    { do: 'connect', from: 'Checkout', to: 'c', label: 'reads' },
    { do: 'add', in: 'root', name: 'Search service', key: 's', type: 'Service' },
    { do: 'add', in: 's', name: 'Indexer' },
    { do: 'connect', from: 'web', to: 's', label: 'queries' },
  ],
  // The third is what an AI app's `picture` tool draws: one box framed in 1200 by 800.
  [{}, { theme: 'dark' }, { steps: [{ go: 'orders' }] }, { W: 1200, H: 800, steps: [{ go: 'orders' }] }],
);
suggestion(
  'change-move-delete',
  'sample',
  [
    { do: 'set', box: 'Payments service', name: 'Money service', description: 'Renamed' },
    { do: 'move', box: 'Refunds', in: '#orders' },
    { do: 'delete', box: 'Mobile app' },
    { do: 'delete', arrow: 'e3' },
    { do: 'set_arrow', arrow: 'e4', label: 'now stores with', dashed: true },
  ],
  [{}, { theme: 'dark' }, { steps: [{ go: 'orders' }] }, { steps: [{ go: 'checkout' }] }, { W: 420, H: 740 }],
);
suggestion(
  'table',
  'sample',
  [
    { do: 'add', in: 'Orders database', name: 'refunds', key: 'r', type: 'Table' },
    { do: 'add', in: 'r', name: 'order_id' },
    { do: 'add', in: 'r', name: 'amount' },
  ],
  [{ steps: [{ go: 'ordersdb' }] }],
);
