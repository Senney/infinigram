// Made-up diagrams that show every type of box and every shape, for the tests that check how things look.
export const KINDS = [
  ...['system', 'app', 'service', 'component', 'class', 'field', 'method', 'step', 'state', 'database'],
  ...['table', 'column', 'queue', 'external', 'actor', 'group', 'note', 'text', 'ink'],
];
export const SHAPES = ['pill', 'ellipse', 'diamond', 'hexagon', 'slant', 'cylinder', 'icon'];
const LEAVES = ['note', 'text', 'ink'],
  ROWS = ['field', 'method', 'column'];

let i = 0;
/** A box. Leaves get what they cannot do without. */
export const box = (kind, x, y, w, h, more = {}) => ({
  id: 'k' + ++i,
  kind,
  name: 'A ' + kind,
  desc: '',
  code: '',
  x,
  y,
  w,
  h,
  kids: [],
  ...(kind === 'text' ? { fs: h * 0.5 } : {}),
  ...(kind === 'ink' ? { sw: 3, pts: [0, 0, 300, (900 * h) / w, 600, 100, 1000, (1000 * h) / w] } : {}),
  ...more,
});
export const diagram = (kids, edges = [], w = 1000, h = 800) => ({
  root: { id: 'root', kind: 'system', name: 'Test', desc: '', code: '', x: 0, y: 0, w, h, kids },
  edges,
});
const fresh = (f) => () => {
  i = 0;
  return f();
};
const inside = (kind) =>
  LEAVES.includes(kind)
    ? []
    : ROWS.includes(kind)
      ? [box('state', 50, 40, 200, 30, { name: 'one' })]
      : ['table', 'class'].includes(kind)
        ? [
            box(kind === 'table' ? 'column' : 'field', 40, 200, 920, 90, { name: 'id', desc: 'bigint' }),
            box(kind === 'table' ? 'column' : 'method', 40, 320, 920, 90, { name: 'total', desc: 'money' }),
          ]
        : [
            box('component', 80, 200, 300, 220, { name: 'First', desc: 'Goes ahead' }),
            box('component', 600, 200, 300, 220, { name: 'Second' }),
          ];
const height = (kind, w) => w * (ROWS.includes(kind) ? 0.16 : 0.72);

/** Every type at a range of widths, from closed to fully open. A unit is a pixel at a zoom of 1. */
export const opening = fresh(() => {
  const widths = [24, 60, 110, 140, 175, 210, 290, 370, 460],
    kids = [];
  let y = 0;
  for (const kind of KINDS) {
    if (LEAVES.includes(kind)) continue;
    let x = 0;
    for (const w of ROWS.includes(kind) ? [...widths, 760, 1000] : widths) {
      kids.push(box(kind, x, y, w, height(kind, w), { desc: 'What it is for', kids: inside(kind) }));
      x += w + 20;
    }
    y += ROWS.includes(kind) ? 190 : 360;
  }
  return diagram(kids);
});

/** Every type, plain, with an icon, coloured, and with long text or code. */
export const kinds = fresh(() => {
  const kids = [],
    long = 'A rather long name that cannot fit on one line',
    text = 'A longer description that has to be wrapped over some lines, and cut off when there are too many of them';
  KINDS.forEach((kind, j) => {
    const w = 170,
      h = height(kind, w),
      y = j * 140;
    [
      {},
      { desc: 'What it is for', icon: 'server' },
      { color: 'yellow', desc: 'Yellow' },
      { color: 'dark', desc: 'Dark', icon: 'zap' },
      { name: long, desc: text },
      { name: kind === 'ink' ? '' : 'two\nlines', desc: text, kids: inside(kind) },
    ].forEach((more, c) => kids.push(box(kind, c * 200, y, w, h, more)));
  });
  return diagram(kids);
});

/** Every shape at a range of sizes, plain, with an icon, coloured and opening. */
export const shapes = fresh(() => {
  const kids = [];
  SHAPES.forEach((shape, j) => {
    const at = (x, w, h, more = {}, kind = 'component') =>
      kids.push(box(kind, x, j * 340, w, h, { shape, name: 'The ' + shape, ...more }));
    at(0, 40, 30, { icon: 'server' });
    at(60, 170, 129);
    at(250, 170, 129, { desc: 'With some words on what it is for' });
    at(440, 170, 129, { icon: 'server', desc: 'With an icon' });
    at(630, 170, 129, { color: 'blue', icon: 'server' });
    at(820, 170, 129, {}, 'database');
    at(1010, 170, 60, {}, 'queue');
    at(1200, 320, 240, { kids: inside('component'), icon: 'server' });
    at(1540, 420, 315, { kids: inside('component'), desc: 'Open' }, 'service');
  });
  return diagram(kids);
});

/** Arrows to all sides of every shape, alone and side by side. */
export const meeting = fresh(() => {
  const kids = [],
    edges = [];
  ['', ...SHAPES].forEach((shape, j) => {
    const x = (j % 4) * 640,
      y = Math.floor(j / 4) * 620,
      own = shape ? { shape } : {},
      mid = box('component', x + 220, y + 220, 170, 130, { name: shape || 'plain', ...own });
    kids.push(mid);
    [
      [220, 20, 1],
      [220, 470, 3],
      [0, 235, 2],
      [440, 235, 3],
    ].forEach(([dx, dy, n], s) => {
      const b = box('service', x + dx, y + dy, 150, 100, { name: 'side ' + s });
      kids.push(b);
      for (let e = 0; e < n; e++)
        edges.push({
          id: `e${j}_${s}_${e}`,
          ...(e % 2 ? { from: b.id, to: mid.id } : { from: mid.id, to: b.id }),
          label: e ? '' : 'to ' + s,
        });
    });
  });
  return diagram(kids, edges);
});
