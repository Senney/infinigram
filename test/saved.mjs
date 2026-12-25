// Compares what a test got with what was saved in test/looks/. UPDATE=1 saves it instead.
import assert from 'node:assert';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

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
