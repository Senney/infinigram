import fs from 'node:fs';
import { expect, test } from 'vitest';
import { layout, type Label, type Layout, type Scene, type Seen } from '../src/arrows';
import { Diagram, type DiagramData } from '../src/model';
import type { Rect } from '../src/routes';
import { fit, settle } from '../src/where';

const corpus = new URL('./corpus/', import.meta.url),
  open = (f: string) => new Diagram(JSON.parse(fs.readFileSync(new URL(f, corpus), 'utf8')) as DiagramData),
  files = fs.readdirSync(corpus).filter((f) => f.endsWith('.izd'));
/** About as wide as real text. */
const measure = (text: string, px: number) => text.length * px * 0.55;
const W = 1200,
  H = 800;
function scene(D: Diagram, id = D.root.id, closer = 1, more: Partial<Scene> = {}): Scene {
  const cam = fit(D, D.byId.get(id)!, { W, H, inset: 0, foot: 0 });
  return {
    D,
    cam: settle(D, { ...cam, k: cam.k * closer }, W, H),
    W,
    H,
    inset: 0,
    boxes: [],
    edge: null,
    marks: null,
    ...more,
  };
}
const all = (s: Seen): Seen[] => [s, ...s.kids.flatMap(all)],
  labels = (l: Layout): Label[] => all(l.top).flatMap((s) => s.labels),
  touch = (a: Rect, b: Rect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
/** Everything that was worked out, without the diagram itself. */
const told = (l: Layout) =>
  JSON.stringify([
    all(l.top).map(({ n, arrows, labels, kids: _, ...s }) => [
      n.id,
      s,
      arrows.map(({ e, ...a }) => [e.id, a]),
      labels.map(({ px, spot }) => [px, spot]),
    ]),
    l.hits.map(([e, ...pq]) => [e.id, pq]),
  ]);

test('an arrow runs from one box to the other, in level and upright pieces', () => {
  const D = open('system-overview.izd'),
    l = layout(scene(D), measure);
  for (const w of all(l.top).flatMap((s) => s.arrows)) {
    expect(w.pts.length).toBeGreaterThan(1);
    w.pts.slice(1).forEach(([x, y], i) => {
      const [u, v] = w.pts[i];
      expect(Math.min(Math.abs(x - u), Math.abs(y - v))).toBeLessThan(1e-6);
    });
  }
});
test.each(files)('labels keep clear of each other, and lie on the picture: %s', (f) => {
  const D = open(f);
  for (const closer of [1, 1.5, 2.5, 4]) {
    const spots = labels(layout(scene(D, D.root.id, closer), measure)).map((n) => n.spot);
    spots.forEach((a, i) => {
      expect(a.x < W && a.y < H && a.x + a.w > 0 && a.y + a.h > 0).toBe(true);
      for (const b of spots.slice(i + 1)) expect(touch(a, b)).toBe(false);
    });
  }
});
test('a label waits until there is room, unless its arrow is selected', () => {
  const D = open('busy-arrows.izd'),
    wide = (text: string, px: number) => 40 * measure(text, px),
    shown = (edge: Scene['edge']) => labels(layout(scene(D, D.root.id, 1, { edge }), wide)).map((n) => n.arrow.e.id),
    waiting = D.edges.find((e) => e.label && !shown(null).includes(e.id))!;
  expect(waiting).toBeDefined();
  expect(shown(waiting)).toContain(waiting.id);
});
test('it leaves the diagram alone, and one picture does not change the next', () => {
  const D = open('system-overview.izd'),
    other = open('busy-arrows.izd'),
    before = JSON.stringify(D),
    s = scene(D),
    first = told(layout(s, measure));
  layout(scene(other), measure);
  layout(scene(D, D.root.kids[0].id, 1, { boxes: [D.root.kids[0]], edge: D.edges[0] }), measure);
  expect(told(layout(s, measure))).toBe(first);
  expect(JSON.stringify(D)).toBe(before);
});
test('something new is marked once, and not again on what is in it', () => {
  const D = open('system-overview.izd'),
    n = D.root.kids.find((k) => k.kids.length)!,
    marks = new Map([n, ...n.kids].map((k) => [k.id, 'add' as const])),
    l = layout(scene(D, n.id, 0.9, { marks }), measure);
  expect(
    all(l.top)
      .filter((s) => s.note)
      .map((s) => s.n),
  ).toEqual([n]);
});
