// What an AI app gets for each type of box: how it is placed, changed and read back.
import { expect, test } from 'vitest';
import { find, outline, read } from '../src/ask';
import { KIND_NAMES, labelOf } from '../src/kinds';
import { LIBRARY } from '../src/library';
import { Diagram, type Box, type Kind } from '../src/model';
import { propose, type Edit } from '../src/propose';

const box = (id: string, kind: Kind, x: number, y: number, w: number, h: number, kids: Box[] = []): Box => ({
  id,
  kind,
  name: id,
  desc: '',
  code: '',
  x,
  y,
  w,
  h,
  kids,
  ...(kind === 'text' ? { fs: 20 } : {}),
  ...(kind === 'ink' ? { sw: 2, pts: [0, 0, 1000, 500] } : {}),
});
const world = () =>
  new Diagram({
    root: box('root', 'system', 0, 0, 1000, 800, [
      box('left', 'service', 50, 50, 220, 160),
      box('right', 'service', 500, 50, 260, 180),
      ...KIND_NAMES.map((k, i) => box('a-' + k, k, (i % 6) * 160, 300 + Math.floor(i / 6) * 120, 130, 90)),
    ]),
    edges: [{ id: 'e', from: 'left', to: 'right' }],
  });
const attempt = (edits: Edit[], id: string) => {
  try {
    const n = propose(world(), edits, [id]).D.byId.get(id)!;
    return [n.kind, n.shape, n.icon, n.color, [n.x, n.y, n.w, n.h].map((v) => Math.round(v)).join(' ')]
      .filter(Boolean)
      .join(', ');
  } catch (err) {
    return (err as Error).message.replace(/^.*so nothing was suggested\. /, '');
  }
};
const types = [...new Set([...LIBRARY.flatMap(([, rows]) => rows.map((r) => r[0])), ...KIND_NAMES.map(labelOf)])];

test('each type is added with the look and size it had', () => {
  expect(
    Object.fromEntries(types.map((type) => [type, attempt([{ do: 'add', in: 'root', name: 'New', type }], 'n')])),
  ).toMatchSnapshot();
});
test('what is added in each type of box, and what cannot hold anything', () => {
  expect(
    Object.fromEntries(KIND_NAMES.map((k) => [k, attempt([{ do: 'add', in: '#a-' + k, name: 'New' }], 'n')])),
  ).toMatchSnapshot();
});
test('each type can or cannot be changed, become a table, and move', () => {
  expect(
    Object.fromEntries(
      KIND_NAMES.map((k) => [
        k,
        [
          attempt([{ do: 'set', box: '#a-' + k, name: 'Other' }], 'a-' + k),
          attempt([{ do: 'set', box: '#a-' + k, type: 'Table' }], 'a-' + k),
          attempt([{ do: 'move', box: '#a-' + k, in: '#left' }], 'a-' + k),
        ],
      ]),
    ),
  ).toMatchSnapshot();
});
test('new tables and classes grow with their rows, and tidying a class puts fields first', () => {
  const plan = propose(
    world(),
    [
      { do: 'add', in: 'root', name: 'T', key: 't', type: 'Table' },
      ...[1, 2, 3, 4, 5].map((i): Edit => ({ do: 'add', in: 't', name: 'c' + i })),
      { do: 'add', in: 'root', name: 'C', key: 'c', type: 'Class' },
      { do: 'add', in: 'c', name: 'run', type: 'Method' },
      { do: 'add', in: 'c', name: 'size', type: 'Field' },
      { do: 'tidy', in: 'c' },
    ],
    Array.from({ length: 9 }, (_, i) => 'n' + i),
  );
  expect(
    ['n0', 'n1', 'n5', 'n6', 'n7', 'n8'].map((i) => {
      const { kind, x, y, w, h } = plan.D.byId.get(i)!;
      return [kind, ...[x, y, w, h].map((v) => Math.round(v))].join(' ');
    }),
  ).toMatchSnapshot();
});
test('each type as it is read', () => {
  const D = world();
  expect([outline(D, D.root), find(D, 'a-'), find(D, '', 'Person'), read(D, D.byId.get('a-ink')!)]).toMatchSnapshot();
});
