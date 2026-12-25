// The diagrams that several recorders work on: the sample, one made from SQL, one with steered arrows.
import { readFileSync } from 'node:fs';
import './stubs';
import { Diagram, type DiagramData } from '../../../src/model';
import { clone } from './common';
import { box, rootOf } from './gen';
import { sqlBoxes } from './sql-diagram';

const sampleData = JSON.parse(readFileSync('src/sample.json', 'utf8')) as DiagramData;
/** The sample as the app has it once it is open. */
export const sample = (): DiagramData => clone(new Diagram(clone(sampleData)).toJSON());

export function sqlDiagram(): DiagramData {
  const { box: db, edges } = sqlBoxes(readFileSync('test/shop.sql', 'utf8').replace(/\r\n/g, '\n'), 'Shop database');
  Object.assign(db, { x: 200, y: 120, w: 600, h: (600 * db.h) / db.w });
  const api = box('api', 'service', 'Shop API', 20, 80, 140, 110, { desc: 'Reads and writes' });
  return new Diagram({
    root: rootOf([api, db], 'Shop'),
    edges: [...edges, { id: 'uses', from: 'api', to: db.id, label: 'SQL' }],
  }).toJSON() as DiagramData;
}

/** The sample with points on some of its arrows, and a few more arrows. */
export function steered(): DiagramData {
  const D = new Diagram(sample());
  D.apply([
    {
      t: 'eadd',
      e: {
        id: 'v1',
        from: 'web',
        to: 'cat',
        label: 'searches',
        via: [
          [350, 20],
          [700, 20],
        ],
      },
    },
    {
      t: 'eadd',
      e: { id: 'v2', from: 'mobile', to: 'ordersdb', label: 'never directly', via: [[20, 760]], dash: 1, color: 'red' },
    },
    {
      t: 'eadd',
      e: {
        id: 'v3',
        from: 'shopper',
        to: 'stripe',
        label: 'card details',
        via: [
          [-60, 700],
          [900, 720],
        ],
        head: 'open',
        tail: 'diamond',
      },
    },
    { t: 'eadd', e: { id: 'v4', from: 'ordersapi', to: 'outbox', label: 'behind', via: [[500, 640]] } },
    { t: 'eadd', e: { id: 'v5', from: 'checkout', to: 'catdb', label: 'stock', via: [[880, 500]], heads: 'both' } },
    { t: 'eadd', e: { id: 'v6', from: 'Cart', to: 'PayClient', label: 'totals', via: [[500, 40]] } },
  ]);
  return clone(D.toJSON());
}

/** Enough to go past the limits of what a model is given at once. */
export function crowded(): DiagramData {
  const kids = Array.from({ length: 30 }, (_, i) =>
    box('s' + i, 'service', `Service ${i}`, 20 + (i % 6) * 160, 100 + Math.floor(i / 6) * 130, 140, 100, {
      kids: Array.from({ length: 15 }, (_, j) =>
        box(
          `c${i}_${j}`,
          'component',
          j < 2 ? 'Handler' : `Part ${i}.${j}`,
          40 + (j % 5) * 185,
          90 + Math.floor(j / 5) * 180,
          150,
          120,
        ),
      ),
    }),
  );
  const edges = Array.from({ length: 260 }, (_, i) => ({
    id: 'a' + i,
    from: `c${i % 30}_${i % 15}`,
    to: `c${(i * 7 + 1) % 30}_${(i * 3 + 2) % 15}`,
    label: i % 3 ? '' : 'calls',
  })).filter((e) => e.from !== e.to);
  return { root: rootOf(kids, 'Crowded'), edges };
}

/** Names that are awkward to read out: long, with line breaks, missing, repeated, or outside the basic alphabet. */
export function awkward(): DiagramData {
  const long = 'A name that goes on '.repeat(12);
  const code = 'fn main() {\n    println!("hi");\n}';
  const kids = [
    box('long', 'service', long, 20, 80, 200, 150, {
      desc: 'spread   over\n\nlines\tand tabs. '.repeat(8),
      color: 'plum',
    }),
    box('blank', 'component', '   ', 260, 80, 200, 150),
    box('ink', 'ink', '', 500, 80, 100, 100, { pts: [0, 0, 500, 500, 1000, 200], sw: 2 }),
    box('note', 'note', 'a note about the queue\nsecond line', 620, 80, 100, 90),
    box('text', 'text', 'Heading', 740, 80, 100, 30, { fs: 24 }),
    box('dup1', 'service', 'Twin', 20, 300, 200, 150, { kids: [box('dup3', 'component', 'Twin', 100, 100, 300, 200)] }),
    box('dup2', 'database', 'twin', 260, 300, 200, 150, { code, kids: [] }),
    box('emoji', 'queue', 'Jobs 🚀 ünïcode Ünïcode ß İstanbul', 500, 300, 200, 150, { desc: 'é'.repeat(200) }),
    box('slash', 'component', 'a / b', 740, 300, 200, 150),
  ];
  for (let i = 0; i < 9; i++) kids.push(box('same' + i, 'component', 'Same', 20 + i * 100, 520, 80, 60));
  return {
    root: rootOf(kids, ''),
    edges: [
      { id: 'x1', from: 'long', to: 'blank', label: 'label   with\nbreaks' },
      { id: 'x2', from: 'blank', to: 'ink', label: '', heads: 'none' },
      { id: 'x3', from: 'dup3', to: 'emoji', label: 'é'.repeat(200), tail: 'one' },
      { id: 'x4', from: 'dup1', to: 'dup2', head: 'none', tail: 'arrow' },
    ],
  };
}
