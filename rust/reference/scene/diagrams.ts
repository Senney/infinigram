// Made-up diagrams for the views: galleries of what can be drawn, and hard cases.
import { excalidrawIcons } from '../../../src/convert';
import { KIND_NAMES, labelOf } from '../../../src/kinds';
import { COLORS } from '../../../src/library';
import { Diagram, type Box, type DiagramData, type Edge, type Kind } from '../../../src/model';
import { Rng, clone } from '../lib/common';
import { ENDS, SHAPES, box, rootOf, random } from '../lib/gen';

const done = (d: DiagramData): DiagramData => clone(new Diagram(clone(d)).toJSON());

const inside = (id: string, n = 3) =>
  Array.from({ length: n }, (_, i) => box(`${id}_${i}`, 'component', 'Part ' + (i + 1), 80 + i * 300, 160, 240, 180));

/** One of each kind, each that can hold something holding it. */
export function kinds(): DiagramData {
  const list: Kind[] = [...KIND_NAMES];
  const kids = list.map((k, i) => {
    const q = box('k_' + k, k, labelOf(k), 20 + (i % 5) * 196, 40 + Math.floor(i / 5) * 180, 180, 140, {
      desc: 'What a ' + labelOf(k).toLowerCase() + ' says about itself at some length',
    });
    if (k === 'field' || k === 'method' || k === 'column') Object.assign(q, { h: 30, desc: 'timestamptz, FK' });
    if (k === 'note') q.name = 'A sticky note with enough words in it to wrap onto several lines';
    if (k === 'text') Object.assign(q, { name: 'Loose text\non two lines', fs: 18, h: 50 });
    if (k === 'ink')
      Object.assign(q, {
        name: '',
        desc: '',
        sw: 3,
        pts: [0, 400, 150, 100, 320, 480, 500, 90, 700, 520, 860, 200, 1000, 350],
      });
    else if (k !== 'note' && k !== 'text')
      q.kids =
        k === 'class'
          ? [
              box('kc_f', 'field', 'id', 40, 120, 920, 90, { desc: 'uuid' }),
              box('kc_m', 'method', 'save()', 40, 230, 920, 90),
            ]
          : k === 'table'
            ? [
                box('kt_a', 'column', 'id', 40, 130, 920, 100, { desc: 'int, PK' }),
                box('kt_b', 'column', 'email', 40, 250, 920, 100, { desc: 'text' }),
              ]
            : inside('k_' + k, k === 'service' ? 1 : 3);
    return q;
  });
  return done({ root: rootOf(kids, 'Kinds'), edges: [] });
}

/** Every shape: with contents, with icon and description, and bare. */
export function shapes(): DiagramData {
  const kids = SHAPES.flatMap((shape, i) => {
    const x = 30 + (i % 4) * 250,
      y = 40 + Math.floor(i / 4) * 200;
    const q = box('sh_' + shape, i % 3 === 2 ? 'queue' : 'service', `${shape} box`, x, y, 200, 150, {
      shape,
      desc: 'A shape with a longer description under it',
      ...(i % 2 ? { icon: 'server' } : {}),
      ...(shape === 'icon' ? { icon: 'user' } : {}),
    });
    q.kids = inside('sh_' + shape, 2);
    return [q];
  });
  const plain = SHAPES.map((shape, i) =>
    box('shp_' + shape, 'component', 'Plain ' + shape, 30 + (i % 4) * 250, 450 + Math.floor(i / 4) * 150, 180, 110, {
      shape,
      ...(shape === 'icon' || shape === 'cylinder' ? { icon: 'database' } : {}),
    }),
  );
  const edges = SHAPES.slice(1).map((s, i) => ({ id: 'se' + i, from: 'shp_' + SHAPES[i], to: 'shp_' + s, label: '' }));
  edges.push(
    ...SHAPES.slice(4).map((s, i) => ({ id: 'sf' + i, from: 'sh_' + SHAPES[i], to: 'sh_' + s, label: 'to ' + s })),
  );
  return done({ root: rootOf([...kids, ...plain], 'Shapes'), edges });
}

/** Every end an arrow can have, at both ends, solid, dashed and in every colour. */
export function arrows(): DiagramData {
  const kids: Box[] = [],
    edges: Edge[] = [];
  const colors = [undefined, ...Object.keys(COLORS)];
  ENDS.forEach((end, i) => {
    const y = 40 + i * 80;
    kids.push(
      box('al' + i, 'component', 'from ' + end, 20, y, 140, 50),
      box('ar' + i, 'component', 'to ' + end, 360, y, 140, 50),
    );
    kids.push(
      box('bl' + i, 'component', 'tail ' + end, 560, y, 140, 50),
      box('br' + i, 'component', 'both ' + end, 860, y + 20, 140, 50),
    );
    edges.push({
      id: 'h' + i,
      from: 'al' + i,
      to: 'ar' + i,
      label: end,
      head: end,
      tail: 'none',
      ...(colors[i % colors.length] ? { color: colors[i % colors.length] } : {}),
    });
    edges.push({
      id: 't' + i,
      from: 'bl' + i,
      to: 'br' + i,
      label: '',
      tail: end,
      head: ENDS[(i + 3) % ENDS.length],
      ...(i % 2 ? { dash: 1 } : {}),
    });
  });
  return done({ root: rootOf(kids, 'Arrow ends'), edges });
}

/** Many arrows with long labels close together, and upright ones. */
export function labels(): DiagramData {
  const kids = [
    box('hub', 'service', 'Hub', 420, 300, 160, 120),
    ...Array.from({ length: 8 }, (_, i) =>
      box('out' + i, 'component', 'Out ' + i, 40 + (i % 4) * 260, i < 4 ? 60 : 620, 140, 80),
    ),
    box('west', 'component', 'West', 30, 320, 140, 80),
    box('east', 'component', 'East', 830, 320, 140, 80),
    box('top', 'component', 'Top', 1080, 40, 120, 70),
    box('bottom', 'component', 'Bottom', 1080, 640, 120, 70),
    box('top2', 'component', 'Top two', 1210, 40, 120, 70),
    box('bottom2', 'component', 'Bottom two', 1210, 640, 120, 70),
  ];
  const edges: Edge[] = [
    ...Array.from({ length: 8 }, (_, i) => ({
      id: 'ho' + i,
      from: 'hub',
      to: 'out' + i,
      label: `sends the ${i} report every night`,
    })),
    ...Array.from({ length: 4 }, (_, i) => ({ id: 'oh' + i, from: 'out' + i, to: 'hub', label: 'answers' })),
    ...Array.from({ length: 5 }, (_, i) => ({ id: 'we' + i, from: 'west', to: 'hub', label: 'request number ' + i })),
    { id: 'eh', from: 'east', to: 'hub', label: 'one' },
    { id: 'tb', from: 'top', to: 'bottom', label: 'an upright label that reads from the bottom' },
    { id: 'tb2', from: 'top2', to: 'bottom2', label: 'and its neighbour beside it' },
    { id: 'short', from: 'out0', to: 'out1', label: 'far too long a label for a short arrow like this one' },
  ];
  return done({ root: rootOf(kids, 'Labels'), edges });
}

const PNG =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAFklEQVR4nGP4z8AARwzIHBSAwYEiAAATDwf5HJh4rwAAAABJRU5ErkJggg==';

/** What goes inside boxes: code, notes, text, drawings, icons, pictures, empty boxes and boundaries. */
export function contents(): DiagramData {
  const [drawn] = excalidrawIcons(
    JSON.stringify({
      library: [
        [
          {
            type: 'rectangle',
            x: 0,
            y: 0,
            width: 120,
            height: 80,
            strokeColor: '#1e1e1e',
            backgroundColor: '#a5d8ff',
            strokeWidth: 3,
          },
          { type: 'ellipse', x: 30, y: 20, width: 60, height: 40, strokeColor: '#e03131', strokeWidth: 3 },
        ],
      ],
    }),
  );
  const colors = Object.keys(COLORS);
  const kids = [
    box('code', 'method', 'withdraw()', 30, 40, 300, 220, {
      code: 'fn withdraw(amount) {\n  if amount > balance {\n    return Err("<no funds> & more");\n  }\n  balance -= amount;\n}\n// a much longer line that decides how big the code can be drawn here',
    }),
    box('codeShort', 'step', 'one line', 360, 40, 200, 150, { code: 'x != y => z' }),
    box('empty', 'service', 'Nothing yet', 590, 40, 380, 290),
    box('group', 'group', 'A teal boundary', 30, 300, 420, 260, {
      color: 'teal',
      kids: [
        box('g1', 'service', 'Inside one', 60, 160, 380, 290, { kids: inside('g1') }),
        box('g2', 'database', 'Inside two', 540, 160, 380, 290, { shape: 'cylinder' }),
      ],
    }),
    box('plainGroup', 'group', 'A boundary', 480, 370, 200, 150),
    box('deepGroup', 'database', 'Store', 700, 370, 270, 200, {
      kids: [
        box('dg', 'group', 'Group on a dark box', 60, 100, 880, 560, {
          kids: [
            box('dg1', 'table', 'rows', 80, 120, 360, 300, { kids: [] }),
            box('dg2', 'text', 'light text on dark', 520, 200, 400, 40, { fs: 40 }),
          ],
        }),
      ],
    }),
    box('pic', 'component', 'Imported picture', 30, 590, 170, 140, { img: 'drawn' }),
    box('picIcon', 'actor', 'Picture as icon', 220, 590, 130, 130, { img: 'drawn', shape: 'icon' }),
    box('png', 'service', 'A raster one', 370, 590, 170, 130, { img: 'raster' }),
    box('gone', 'service', 'Missing picture', 560, 590, 150, 120, { img: 'nope', icon: 'no-such-icon' }),
    box('t1', 'text', 'Big heading', 730, 590, 240, 50, { fs: 40 }),
    box('t2', 'text', 'coloured\ntext', 730, 660, 200, 60, { fs: 20, color: 'red' }),
    ...colors.map((c, i) =>
      box('c_' + c, 'component', c + ' box', 30 + i * 140, 750, 120, 90, {
        color: c,
        desc: 'Coloured ' + c,
        icon: 'cog',
        kids: inside('c_' + c, 2),
      }),
    ),
    ...colors.map((c, i) => box('n_' + c, 'note', c + ' note', 30 + i * 140, 870, 110, 90, { color: c })),
    ...colors.map((c, i) =>
      box('i_' + c, 'ink', '', 30 + i * 140, 980, 110, 60, {
        color: c,
        sw: 4,
        pts: [0, 0, 300, 500, 600, 100, 1000, 450],
      }),
    ),
    ...colors.map((c, i) => box('x_' + c, 'text', c, 30 + i * 140, 1060, 100, 30, { fs: 22, color: c })),
    box('ink', 'ink', '', 1000, 40, 200, 160, { sw: 2.5, pts: [0, 0, 1000, 800] }),
    box('dot', 'ink', '', 1000, 220, 40, 40, { sw: 6, pts: [0, 0, 500, 500, 1000, 0, 500, 700, 100, 100] }),
    box('icons', 'actor', 'An icon', 1000, 300, 120, 130, { shape: 'icon', icon: 'brain', desc: 'bare icon' }),
    box('ext', 'external', 'External', 1000, 460, 190, 140, { icon: 'plug', desc: 'Dashed outline' }),
    box('noname', 'component', '', 1000, 620, 190, 100),
    box(
      'wide',
      'component',
      'A name far too long to fit in the little box that it was given here',
      1000,
      740,
      140,
      90,
      { desc: 'And a description that also goes on and on until it has to be cut off somewhere sensible' },
    ),
    box('rows', 'class', 'Rows with long names', 1000, 860, 280, 220, {
      kids: [
        box('rw1', 'field', 'a_field_with_a_really_very_long_name_indeed', 40, 120, 920, 100, {
          desc: 'a type that is also very long, more than fits',
        }),
        box('rw2', 'method', 'short()', 40, 240, 920, 100),
      ],
    }),
  ];
  return done({
    root: rootOf(kids, 'Contents'),
    edges: [
      { id: 'p1', from: 'pic', to: 'png', label: 'picture' },
      { id: 'd1', from: 'code', to: 'g1', label: 'into a closed box' },
      { id: 'd2', from: 'dg1', to: 'empty', label: 'out of a dark box', dash: 1 },
    ],
    assets: { drawn, raster: { name: 'raster', src: PNG, ratio: 0.5 } },
  });
}

/** Levels inside levels, 120 of them. */
export function deep(): DiagramData {
  let next: Box | null = null;
  const edges: Edge[] = [];
  for (let i = 120; i >= 1; i--) {
    const q = box('d' + i, i % 2 ? 'service' : 'component', 'Level ' + i, 300, 150, 560, 400, {
      desc: 'Goes further down',
    });
    if (next) {
      q.kids = [box('side' + i, 'component', 'Beside ' + (i + 1), 50, 220, 160, 120), next];
      edges.push({ id: 'de' + i, from: 'side' + i, to: next.id, label: 'into ' + (i + 1) });
    }
    if (i % 10 === 0) q.color = ['blue', 'teal', 'green', 'plum', 'yellow'][(i / 10) % 5];
    next = q;
  }
  return done({ root: rootOf([next!], 'Very deep'), edges });
}

/** Boxes a very long way apart, and very small ones. */
export function far(): DiagramData {
  const kids = [
    box('f1', 'service', 'Home', 100, 100, 200, 150, { kids: inside('f1') }),
    box('f2', 'service', 'Quite far', 1e6, 100, 200, 150, { kids: inside('f2') }),
    box('f3', 'service', 'Very far', -3e9, 2e9, 200, 150, { kids: inside('f3') }),
    box('f4', 'service', 'Tiny', 400, 400, 0.002, 0.0015, { kids: inside('f4') }),
    box('f5', 'service', 'Huge', 5000, -4000, 3e5, 2e5, { kids: inside('f5') }),
  ];
  return done({
    root: rootOf(kids, 'Far apart'),
    edges: [
      { id: 'fe1', from: 'f1', to: 'f2', label: 'a long way' },
      { id: 'fe2', from: 'f1', to: 'f3', label: 'much further' },
      { id: 'fe3', from: 'f1', to: 'f4', label: 'tiny' },
      { id: 'fe4', from: 'f1_0', to: 'f2_0', label: 'from inside' },
    ],
  });
}

/** 3,000 boxes on one level, with arrows between neighbours. */
export function thousands(): DiagramData {
  const r = new Rng('thousands'),
    cols = 75,
    kids: Box[] = [],
    edges: Edge[] = [];
  for (let i = 0; i < 3000; i++)
    kids.push(
      box('m' + i, i % 7 ? 'component' : 'service', 'Item ' + i, (i % cols) * 100, Math.floor(i / cols) * 100, 70, 50),
    );
  for (let i = 0; i < 3000; i++) {
    const to = i + r.pick([1, cols, cols + 1, 3]);
    if (i % 2 === 0 && to < 3000)
      edges.push({ id: 'me' + i, from: 'm' + i, to: 'm' + to, label: i % 10 ? '' : 'calls' });
  }
  return done({ root: rootOf(kids, 'Thousands'), edges });
}

export function mixed(seed: string, via = false): DiagramData {
  return done(random(new Rng(seed), { depth: 3, most: 7, arrows: 1.1, via }));
}
