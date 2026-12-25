// Compares what a test got with what was saved in test/looks/ and test/pictures/. UPDATE=1 saves it instead.
import assert from 'node:assert';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';

const folder = new URL('./looks/', import.meta.url);
mkdirSync(folder, { recursive: true });
/** The same drawing in fewer words: icons and what never changes are left out. */
const brief = (svg) =>
  svg
    .replace(/ (xml:space|dy|stroke-linecap|stroke-linejoin)="[^"]*"/g, '')
    .replace(/ font-family="([^"]*)"/g, (_, f) => (f.includes('Mono') ? ' mono' : ''))
    .replace(/<path d="([^"]{12})[^"]*" transform/g, '<icon d="$1" transform')
    .replace(/-?\d*\.\d+/g, (v) => String(+(+v).toFixed(1)));
const NUMBER = /-?\d+(?:\.\d+)?/g;
/** Text and order have to be the same. Numbers may differ a little, because systems measure text differently. */
export function compare(name, svg) {
  const file = new URL(name + '.svg.txt', folder),
    now = brief(svg);
  if (process.env.UPDATE) return writeFileSync(file, now);
  assert(existsSync(file), `There is no test/looks/${name}.svg.txt. Make it with UPDATE=1.`);
  const a = readFileSync(file, 'utf8').split('\n'),
    b = now.split('\n');
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if (a[i] === b[i]) continue;
    const [p, q] = [a[i] ?? '', b[i] ?? ''],
      [m, n] = [p.match(NUMBER) ?? [], q.match(NUMBER) ?? []];
    const same = p.replace(NUMBER, '#') === q.replace(NUMBER, '#') && m.every((v, k) => Math.abs(v - n[k]) <= 0.6);
    assert(same, `${name}, line ${i + 1}\n  was ${p.slice(0, 400)}\n  now ${q.slice(0, 400)}`);
  }
}

/** The same for anything that fits in JSON, a line for each entry. */
export function compareList(name, list) {
  const file = new URL(name + '.txt', folder),
    now = list.map((v) => (typeof v === 'string' ? v : JSON.stringify(v))).join('\n') + '\n';
  if (process.env.UPDATE) return writeFileSync(file, now);
  assert(existsSync(file), `There is no test/looks/${name}.txt. Make it with UPDATE=1.`);
  assert.deepEqual(now.split('\n'), readFileSync(file, 'utf8').split('\n'));
}

// ---------- pictures ----------
const pictures = new URL('./pictures/', import.meta.url),
  results = new URL('../test-results/', import.meta.url);
/** Forgets old differences and, before saving again, the old pictures. Those in folders belong to other tests. */
export function clearPictures() {
  rmSync(results, { recursive: true, force: true });
  if (!process.env.UPDATE) return;
  mkdirSync(pictures, { recursive: true });
  for (const f of readdirSync(pictures)) if (f.endsWith('.png')) rmSync(new URL(f, pictures));
}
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

/** Compares a picture, given as a data address, with test/pictures/(name).png. The page does the counting. */
export async function comparePicture(p, name, now) {
  const at = new URL(name + '.png', pictures),
    write = (to, url) => {
      mkdirSync(new URL('.', to), { recursive: true });
      writeFileSync(to, Buffer.from(url.slice(url.indexOf(',') + 1), 'base64'));
    };
  if (process.env.UPDATE) return write(at, now);
  assert(existsSync(at), `There is no test/pictures/${name}.png. Make it with UPDATE=1.`);
  const was = 'data:image/png;base64,' + readFileSync(at).toString('base64'),
    { off, picture } = await p.evaluate(difference, [was, now]);
  if (off <= ALLOWED) return;
  write(new URL(name + '.png', results), picture);
  assert.fail(`${off} pixels differ. See test-results/${name}.png: before, after and the difference.`);
}
