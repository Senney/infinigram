// A made-up system of about 100,000 boxes, for measuring speed: 50 services, 40 components each, 50 classes each.
import { UNIT, type Box, type DiagramData, type Edge, type Kind } from './model';

export function stress(): DiagramData {
  let i = 0;
  const grid = (kind: Kind, name: string, n: number, cols: number, below?: () => Box[]): Box[] =>
    Array.from({ length: n }, (_, j) => {
      const g = 20,
        w = (UNIT - g * (cols + 1)) / cols,
        rows = Math.ceil(n / cols),
        h = (720 - g * rows) / rows;
      return {
        id: 'b' + ++i,
        kind,
        name: `${name} ${j + 1}`,
        desc: '',
        code: '',
        x: g + (j % cols) * (w + g),
        y: 85 + Math.floor(j / cols) * (h + g),
        w,
        h: Math.min(h, w * 0.8),
        kids: below?.() ?? [],
      };
    });
  const kids = grid('service', 'Service', 50, 10, () =>
      grid('component', 'Component', 40, 8, () => grid('class', 'Class', 50, 10)),
    ),
    edges: Edge[] = [];
  kids.forEach((s, a) => {
    s.kids.forEach((c, b) => {
      if (b % 8 < 7) edges.push({ id: `l${a}_${b}`, from: c.id, to: s.kids[b + 1].id, label: '' });
    });
    if (a % 10 < 9)
      edges.push({ id: 'k' + a, from: s.kids[7].kids[0].id, to: kids[a + 1].kids[0].kids[0].id, label: '' });
  });
  return {
    root: { id: 'root', kind: 'system', name: 'Speed test', desc: '', code: '', x: 0, y: 0, w: 1000, h: 800, kids },
    edges,
  };
}
