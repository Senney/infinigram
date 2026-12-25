// Compares pictures of the canvas with the saved ones: node test/pictures.mjs. Build first.
// Every diagram in test/corpus/ is drawn whole, in both themes, then two levels further in, and with a box and an arrow
// selected. To cover something new, add a made-up diagram there and run this with UPDATE=1, which saves the pictures in
// test/pictures/. When a picture differs, the old one, the new one and the difference are put in test-results/.
import assert from 'node:assert';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { finish, group } from './harness.mjs';

const corpus = new URL('./corpus/', import.meta.url),
  saved = new URL('./pictures/', import.meta.url),
  results = new URL('../test-results/', import.meta.url);
const update = !!process.env.UPDATE;
if (update) rmSync(saved, { recursive: true, force: true });
mkdirSync(saved, { recursive: true });
rmSync(results, { recursive: true, force: true });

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

/** Counts the pixels of each picture that have nothing like them in the same place, or right beside it, in the other.
 *  So smoother or shifted edges, by up to a pixel, are let through. Runs in the page. */
async function difference([was, now]) {
  const load = async (src) => {
    const i = new Image();
    i.src = src;
    await i.decode();
    const c = document.createElement('canvas');
    c.width = i.width;
    c.height = i.height;
    const g = c.getContext('2d');
    g.drawImage(i, 0, 0);
    return { c, W: i.width, H: i.height, d: g.getImageData(0, 0, i.width, i.height).data };
  };
  const a = await load(was),
    b = await load(now),
    { W, H } = a;
  if (W !== b.W || H !== b.H) return { off: Infinity, picture: now };
  const near = (p, q, i) => {
    const like = (j) =>
      Math.max(Math.abs(p[i] - q[j]), Math.abs(p[i + 1] - q[j + 1]), Math.abs(p[i + 2] - q[j + 2])) <= 40;
    if (like(i)) return true;
    const x = (i / 4) % W,
      y = Math.floor(i / 4 / W);
    for (let v = Math.max(0, y - 1); v <= Math.min(H - 1, y + 1); v++)
      for (let u = Math.max(0, x - 1); u <= Math.min(W - 1, x + 1); u++) if (like((v * W + u) * 4)) return true;
    return false;
  };
  let off = 0;
  const all = document.createElement('canvas');
  all.width = W * 3;
  all.height = H;
  const g = all.getContext('2d');
  g.drawImage(a.c, 0, 0);
  g.drawImage(b.c, W, 0);
  g.globalAlpha = 0.25;
  g.drawImage(b.c, 2 * W, 0);
  g.globalAlpha = 1;
  g.fillStyle = '#f0f';
  for (let i = 0; i < a.d.length; i += 4)
    if (!near(a.d, b.d, i) || !near(b.d, a.d, i)) {
      off++;
      g.fillRect(2 * W + ((i / 4) % W) - 1, Math.floor(i / 4 / W) - 1, 3, 3);
    }
  return { off, picture: off ? all.toDataURL() : null };
}
/** A few stray pixels say nothing. */
const ALLOWED = 12;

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
          const now = await p.evaluate(() => (__zoom.render(), document.getElementById('c').toDataURL())),
            at = new URL(name + '.png', saved),
            write = (to, url) => writeFileSync(to, Buffer.from(url.slice(url.indexOf(',') + 1), 'base64'));
          if (update) return write(at, now);
          assert(existsSync(at), `There is no test/pictures/${name}.png. Make it with UPDATE=1.`);
          const was = 'data:image/png;base64,' + readFileSync(at).toString('base64'),
            { off, picture } = await p.evaluate(difference, [was, now]);
          if (off <= ALLOWED) return;
          mkdirSync(results, { recursive: true });
          write(new URL(name + '.png', results), picture);
          assert.fail(`${off} pixels differ. See test-results/${name}.png: before, after and the difference.`);
        });
      }
    }
  });
await Promise.all([0, 1, 2].map((k) => look(files.filter((_, i) => i % 3 === k))));
await finish();
