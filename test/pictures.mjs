// Compares pictures of the canvas with the saved ones: node test/pictures.mjs. Build first.
// Every diagram in test/corpus/ is drawn whole, in both themes, then two levels further in, and with a box and an arrow
// selected. To cover something new, add a made-up diagram there and run this with UPDATE=1, which saves the pictures in
// test/pictures/. When a picture differs, the old one, the new one and the difference are put in test-results/.
import { readFileSync, readdirSync } from 'node:fs';
import { finish, group } from './harness.mjs';
import { clearPictures, comparePicture } from './saved.mjs';

const corpus = new URL('./corpus/', import.meta.url);
clearPictures();

/** What to look at in a diagram. Each of these runs in the page. */
const VIEWS = {
  whole: () => __zoom.go(__zoom.D.root.id),
  dark: () => __zoom.go(__zoom.D.root.id),
  inside: () => __zoom.go(busiest(__zoom.D.root).id),
  deeper: () => __zoom.go(busiest(busiest(__zoom.D.root)).id),
  'box-selected': () => {
    const count = new Map();
    for (const e of __zoom.D.edges)
      for (const n of __zoom.D.ends(e)) {
        const top = __zoom.D.path(n)[1];
        count.set(top, (count.get(top) ?? 0) + 1);
      }
    __zoom.go(__zoom.D.root.id);
    __zoom.select([...count].sort((a, b) => b[1] - a[1])[0]?.[0] ?? __zoom.D.root.kids[0]);
  },
  'arrow-selected': () => {
    __zoom.go(__zoom.D.root.id);
    __zoom.select([], __zoom.D.edges.find((e) => e.via) ?? __zoom.D.edges[0]);
  },
};

const files = readdirSync(corpus).filter((f) => f.endsWith('.izd'));
const look = (some) =>
  group(async ({ p, ok }) => {
    await p.setViewportSize({ width: 1000, height: 640 });
    await p.evaluate(() => {
      const size = (n) => n.kids.reduce((s, k) => s + 1 + size(k), 0);
      window.busiest = (n) => n.kids.reduce((a, k) => (size(k) > size(a) ? k : a), n.kids[0] ?? n);
      return Promise.all([...document.fonts].map((f) => f.load()));
    });
    await p.click('#blib'); // the panel would take up part of the view
    for (const file of some) {
      const diagram = JSON.parse(readFileSync(new URL(file, corpus), 'utf8'));
      for (const [view, show] of Object.entries(VIEWS)) {
        const name = `${file.replace('.izd', '')}-${view}`;
        await ok(`picture of ${name}`, async () => {
          await p.evaluate((t) => (document.documentElement.dataset.theme = t), view === 'dark' ? 'dark' : 'light');
          await p.evaluate((d) => __zoom.load(d), diagram);
          await p.evaluate(show);
          await p.evaluate(() => __zoom.render());
          await p.waitForTimeout(Object.keys(diagram.assets ?? {}).length ? 250 : 60);
          const now = await p.evaluate(() => (__zoom.render(), document.getElementById('c').toDataURL()));
          await comparePicture(p, name, now);
        });
      }
    }
  });
await Promise.all([0, 1, 2].map((k) => look(files.filter((_, i) => i % 3 === k))));
await finish();
