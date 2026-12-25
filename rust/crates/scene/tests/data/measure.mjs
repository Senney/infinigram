// Measures, in the browser that made the recordings, the texts that the replays ask for and `scene/widths.json` does
// not hold, and writes them to widths.json beside this file. From the root of the repository:
//   WIDTH_MISSES=1 cargo test --manifest-path rust/Cargo.toml -p infinigram-scene -- --nocapture --test-threads=1 > misses.txt
//   node rust/crates/scene/tests/data/measure.mjs misses.txt
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import fs from 'node:fs';
const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const root = here('../../../../../');
const require = createRequire(root + 'package.json');
const { chromium } = require('playwright-core');
const fonts = [
  ['Schibsted Grotesk', 400, 'schibsted-grotesk-latin-400-normal'], ['Schibsted Grotesk', 500, 'schibsted-grotesk-latin-500-normal'],
  ['Schibsted Grotesk', 700, 'schibsted-grotesk-latin-700-normal'], ['JetBrains Mono', 400, 'jetbrains-mono-latin-400-normal'],
  ['JetBrains Mono', 600, 'jetbrains-mono-latin-600-normal'],
];
const css = fonts.map(([f, w, n]) => `@font-face{font-family:"${f}";font-weight:${w};src:url(data:font/woff2;base64,${fs.readFileSync(`${root}public/fonts/${n}.woff2`).toString('base64')}) format("woff2")}`).join('');
const family = (i) => (i < 3 ? '"Schibsted Grotesk",system-ui,sans-serif' : '"JetBrains Mono",ui-monospace,monospace');
const b = await chromium.launch({ executablePath: process.env.CHROME });
const p = await b.newPage();
await p.setContent(`<style>${css}</style><body></body>`);
await p.evaluate(async () => { for (const f of document.fonts) await f.load(); await document.fonts.ready; });
const measure = (asks) => p.evaluate((asks) => { const g = document.createElement('canvas').getContext('2d'); return asks.map(([w, px, fam, s]) => { g.font = `${w} ${px.toFixed(1)}px ${fam}`; return g.measureText(s).width; }); }, asks);
// Does this browser measure as the one that made the recordings?
const rec = JSON.parse(fs.readFileSync(root + 'rust/reference/data/scene/widths.json'));
const all = [], want = [];
for (const c of rec.cases) if (!c.fallback) for (let f = 0; f < 5; f++) rec.sizes.forEach((px, j) => { all.push([fonts[f][1], px, family(f), c.s]); want.push(c.w[f][j]); });
const got = await measure(all);
console.log('recorded widths', want.length, 'differing', got.filter((v, i) => v !== want[i]).length);
const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n').filter((l) => /^\.*miss\t/.test(l));
const misses = [...new Set(lines.map((l) => l.slice(l.indexOf('miss'))))].sort().map((l) => { const [, f, px, s] = l.split('\t'); return [Number(f), Number(px), JSON.parse(s)]; });
const w = await measure(misses.map(([f, px, s]) => [fonts[f][1], px, family(f), s]));
fs.writeFileSync(here('widths.json'), '[\n' + misses.map(([f, px, s], i) => JSON.stringify([f, px, s, w[i]])).join(',\n') + '\n]\n');
console.log('wrote', misses.length);
await b.close();
