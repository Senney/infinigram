import { excalidrawIcons } from '../../../src/convert';
import { Rng, write } from '../lib/common';

const r = new Rng('convert');
const el = (type: string, x: number, y: number, width: number, height: number, more: object = {}) => ({
  type,
  x,
  y,
  width,
  height,
  strokeColor: '#1e1e1e',
  backgroundColor: 'transparent',
  strokeWidth: 2,
  opacity: 100,
  ...more,
});
const lib = (...items: [string | undefined, object[]][]) =>
  JSON.stringify({
    type: 'excalidrawlib',
    version: 2,
    libraryItems: items.map(([name, elements]) => ({ name, elements })),
  });
const old = (...items: object[][]) => JSON.stringify({ type: 'excalidrawlib', version: 1, library: items });
const points = (n: number, size = 100) =>
  Array.from({ length: n }, (_, i): [number, number] => (i ? [r.num(-size, size), r.num(-size, size)] : [0, 0]));

const inputs: [string, string][] = [
  [
    'rectangles',
    lib(
      ['Square', [el('rectangle', 0, 0, 100, 60)]],
      ['Round', [el('rectangle', 10.555, 20.444, 80, 120, { roundness: { type: 3 }, backgroundColor: '#ffc9c9' })]],
    ),
  ],
  [
    'ellipse-diamond',
    lib(
      ['Ring', [el('ellipse', -30, -40, 101, 51, { strokeStyle: 'dashed' })]],
      ['Choice', [el('diamond', 5, 5, 90, 70, { strokeStyle: 'dotted', opacity: 40 })]],
    ),
  ],
  [
    'lines',
    lib(
      [
        'Open',
        [
          el('line', 0, 0, 100, 50, {
            points: [
              [0, 0],
              [50, 50],
              [100, 0],
            ],
          }),
        ],
      ],
      [
        'Closed',
        [
          el('line', 0, 0, 100, 50, {
            points: [
              [0, 0],
              [50, 50],
              [100, 0],
              [1, 1],
            ],
            backgroundColor: '#a5d8ff',
          }),
        ],
      ],
      [
        'Nearly closed',
        [
          el('line', 0, 0, 10, 10, {
            points: [
              [0, 0],
              [10, 10],
              [3, 0],
            ],
          }),
        ],
      ],
      [
        'Two points back',
        [
          el('line', 0, 0, 1, 1, {
            points: [
              [0, 0],
              [1, 1],
            ],
          }),
        ],
      ],
    ),
  ],
  [
    'arrows',
    lib(
      [
        'Right',
        [
          el('arrow', 0, 0, 100, 0, {
            points: [
              [0, 0],
              [100, 0],
            ],
          }),
        ],
      ],
      [
        'Bent',
        [
          el('arrow', 4, 9, 80, 80, {
            points: [
              [0, 0],
              [0, 80],
              [80, 80],
            ],
            strokeStyle: 'dashed',
          }),
        ],
      ],
    ),
  ],
  [
    'freedraw',
    lib(
      ['Scribble', [el('freedraw', 12, 18, 200, 200, { points: points(40), strokeWidth: 4 })]],
      ['Draw', [el('draw', -5, -5, 50, 50, { points: points(6, 30) })]],
    ),
  ],
  [
    'text',
    lib(
      ['Left', [el('text', 0, 0, 120, 25, { text: 'Hello <world> & "friends"', fontSize: 20 })]],
      [
        undefined,
        [
          el('text', 0, 0, 120, 50, {
            text: 'Centred\nsecond line',
            fontSize: 16,
            textAlign: 'center',
            strokeColor: '#e03131',
          }),
        ],
      ],
      ['', [el('text', 3, 4, 10, 10, { text: "no size 'given'" })]],
      [undefined, [el('rectangle', 0, 0, 10, 10), el('text', 1, 1, 8, 8, { text: '' })]],
      [undefined, [el('rectangle', 0, 0, 10, 10)]],
    ),
  ],
  [
    'turned-and-faint',
    lib(
      ['Turned', [el('rectangle', 0, 0, 100, 40, { angle: Math.PI / 6, opacity: 0 })]],
      ['Turned text', [el('text', 0, 0, 40, 20, { text: 'a', fontSize: 20, angle: 1.2345 })]],
    ),
  ],
  [
    'colours',
    lib(
      ['None', [el('rectangle', 0, 0, 10, 10, { strokeColor: 'transparent', backgroundColor: '' })]],
      ['Missing', [{ type: 'ellipse', x: 0, y: 0, width: 10, height: 10 }]],
      ['Odd', [el('rectangle', 0, 0, 10, 10, { strokeColor: '"><script>', strokeWidth: 0 })]],
    ),
  ],
  [
    'deleted-and-empty',
    lib(
      ['Gone', [el('rectangle', 0, 0, 10, 10, { isDeleted: true })]],
      ['Kept', [el('rectangle', 0, 0, 10, 10, { isDeleted: true }), el('ellipse', 50, 50, 10, 10)]],
      ['Nothing', []],
      ['Unknown', [el('frame', 0, 0, 10, 10)]],
    ),
  ],
  // 0.125 and 2.675 sit on or next to a tie at two places.
  [
    'rounding',
    lib([
      'Ties',
      [
        el('rectangle', 0.125, -0.125, 2.675, 1.005, { strokeWidth: 0.375 }),
        el('line', 0.005, 0.015, 1, 1, {
          points: [
            [0, 0],
            [1.125, -2.375],
            [-0.001, 100.0049],
          ],
        }),
      ],
    ]),
  ],
  [
    'old-format',
    old(
      [el('rectangle', 0, 0, 40, 30)],
      [el('ellipse', 0, 0, 30, 30), el('text', 0, 0, 30, 10, { text: 'Named by text\nmore', fontSize: 10 })],
      [],
    ),
  ],
  [
    'many-mixed',
    lib(
      ...Array.from({ length: 12 }, (_, i): [string, object[]] => [
        'Mix ' + i,
        Array.from({ length: r.int(1, 6) }, () => {
          const type = r.pick(['rectangle', 'ellipse', 'diamond', 'line', 'arrow', 'freedraw', 'text']);
          return el(type, r.num(-300, 300), r.num(-300, 300), r.num(1, 200), r.num(1, 200), {
            ...(['line', 'arrow', 'freedraw'].includes(type) ? { points: points(r.int(2, 8)) } : {}),
            ...(type === 'text' ? { text: 'label ' + r.int(1, 9), fontSize: r.pick([16, 20, 28]) } : {}),
            ...(r.chance(0.2) ? { angle: r.num(0, 6.28) } : {}),
            ...(r.chance(0.3) ? { backgroundColor: '#b2f2bb' } : {}),
            ...(r.chance(0.3) ? { opacity: r.int(0, 100) } : {}),
          });
        }),
      ]),
    ),
  ],
  ['empty-library', lib()],
  ['not-a-library', '{"type":"excalidraw","elements":[]}'],
  ['not-json', 'hello'],
];
const cases = inputs.map(([name, text]) => {
  try {
    return { name, text, assets: excalidrawIcons(text) };
  } catch (err) {
    return { name, text, error: err instanceof SyntaxError ? null : (err as Error).message };
  }
});
write('convert.json', {}, cases);
