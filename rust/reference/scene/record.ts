// Draws the views in headless Chromium, and asks the built app about dragging. record.mjs builds both pages first.
import { isDeepStrictEqual } from 'node:util';
import path from 'node:path';
import { writeFileSync, mkdirSync } from 'node:fs';
import { chromium, type Page } from 'playwright';
import { preview } from 'vite';
import { OUT, Rng, json, write } from '../lib/common';
import { WORDS } from '../lib/gen';
import { sample, steered } from '../lib/diagrams';
import { diagrams, views, type Spec } from './specs';
import type { DiagramData } from '../../../src/model';

const [, , , pageDir, appDir] = process.argv;
const serve = async (outDir: string) => {
  const s = await preview({
    configFile: false,
    logLevel: 'error',
    build: { outDir },
    preview: { port: 0, host: '127.0.0.1' },
  });
  return {
    url: `http://127.0.0.1:${(s.httpServer.address() as { port: number }).port}/`,
    close: () => s.httpServer.close(),
  };
};
const pages = await serve(path.resolve(pageDir)),
  app = await serve(path.resolve(appDir));
const browser = await chromium.launch({
  executablePath: process.env.CHROME || undefined,
  args: ['--no-sandbox', '--font-render-hinting=none'],
});

const errors: string[] = [];
async function open(url: string, ready: (p: Page) => Promise<unknown>, viewport = { width: 1280, height: 800 }) {
  const ctx = await browser.newContext({ viewport, colorScheme: 'light' }),
    p = await ctx.newPage();
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  await p.goto(url);
  await ready(p);
  return p;
}
const harness = () => open(pages.url, (p) => p.waitForFunction(() => window.ref));

mkdirSync(path.join(OUT, 'scene/diagrams'), { recursive: true });
for (const [name, d] of Object.entries(diagrams))
  writeFileSync(path.join(OUT, `scene/diagrams/${name}.json`), json(d) + '\n');

type Drawn = Awaited<ReturnType<typeof window.ref.draw>>;
const settings = (s: Spec) => ({
  name: s.name,
  diagram: s.diagram,
  W: s.W ?? 1280,
  H: s.H ?? 800,
  theme: s.theme ?? 'light',
  inset: s.inset ?? 0,
  readOnly: !!s.readOnly,
  selected: s.selected ?? [],
  edge: s.edge ?? null,
  marks: s.marks ?? null,
});

const p = await harness();
const drawn: unknown[] = [];
for (const s of views) {
  try {
    const d: Drawn = await p.evaluate(([s, data]) => window.ref.draw(s as Spec, data as string), [
      s,
      json(diagrams[s.diagram]),
    ] as const);
    drawn.push({ ...settings(s), ...d });
  } catch (err) {
    throw new Error(`View ${s.name}: ${(err as Error).message}`);
  }
}
write('scene/views.json', {}, drawn);

// ---------- what is under the pointer ----------
const r = new Rng('hits');
const probed: Spec[] = [
  'sample-root-light',
  'sample-in-orders',
  'sample-in-checkout',
  'sample-in-ordersdb',
  'sample-selected-arrow',
  'sample-fade-orders-335',
  'steered-selected-v1',
  'steered-selected-v3',
  'contents-fit',
  'shapes-half-light',
  'arrows-ends',
  'labels-crowded',
  'deep-59',
  'mixed2-root',
  'kinds-open',
  'far-root',
].map((n) => {
  const s = views.find((v) => v.name === n);
  if (!s) throw new Error('No view ' + n);
  return s;
});
const hits: unknown[] = [];
for (const s of probed) {
  const d: Drawn = await p.evaluate(([s, data]) => window.ref.draw(s as Spec, data as string), [
    s,
    json(diagrams[s.diagram]),
  ] as const);
  const lines = (await p.evaluate(() => window.ref.segments())) as [string, [number, number], [number, number]][];
  const W = s.W ?? 1280,
    H = s.H ?? 800,
    points: [number, number][] = [];
  for (let i = 0; i < 8; i++) points.push([r.num(0, W), r.num(0, H)]);
  for (const [, x, y, w, h] of r.some(d.boxes, 8)) points.push([x + w * r.num(0, 1), y + h * r.num(0, 1)]);
  for (const [, a, b] of r.some(lines, 10)) {
    const t = r.num(0, 1);
    points.push([
      a[0] + (b[0] - a[0]) * t + r.pick([0, 3, 6.5, 7.5, -5]),
      a[1] + (b[1] - a[1]) * t + r.pick([0, 2, -6.5, -8]),
    ]);
  }
  for (const dot of d.dots ?? []) points.push([dot.at[0] + r.num(-6, 6), dot.at[1] + r.num(-6, 6)]);
  const inked = d.boxes.filter(([id]) => /ink|^i_|dot/.test(id));
  for (const [, x, y, w, h] of inked) points.push([x + w / 2, y + h / 2], [x, y]);
  hits.push({
    name: s.name,
    view: s.name,
    segments: lines,
    anchors: await p.evaluate(() => window.ref.anchors()),
    points: await p.evaluate((q) => window.ref.probe(q), points),
  });
}
write('scene/hits.json', {}, hits);

// ---------- text widths ----------
const strings = new Set<string>([
  '',
  ' ',
  'a',
  'W',
  'i',
  '…',
  '→',
  '×',
  '~',
  '+',
  'AVATAR',
  'To. Ty, Yo',
  'fi fl ffi',
  '!= => -> <= >= === /* */ ::',
  'Nothing in here.',
  'Drag a shape in, or press B and draw a box.',
  'Empty so far. Draw in here, or drag a shape in.',
  '0123456789',
  'iiiiiiiiii',
  'WWWWWWWWWW',
  'café größe naïve',
  '名前',
  'Jobs 🚀',
  '“quotes” — and – dashes',
]);
const walk = (n: (typeof diagrams)[string]['root']) => {
  for (const t of [n.name, ...n.desc.split('\n'), ...n.code.split('\n')]) if (t && strings.size < 250) strings.add(t);
  n.kids.forEach(walk);
};
for (const d of ['sample', 'contents', 'labels', 'arrows', 'kinds']) {
  diagrams[d].edges?.forEach((e) => e.label && strings.size < 250 && strings.add(e.label));
  walk(diagrams[d].root);
}
while (strings.size < 320)
  strings.add(
    Array.from({ length: r.int(1, 6) }, () =>
      r.pick([...WORDS, 'A', 'To', 'Wa', 'f()', 'id:', '12.5', '{x}', '&', '<T>']),
    ).join(r.pick([' ', ' ', '', '_', '.'])),
  );
const sizes = [3.5, 6.1, 9, 12, 13.3, 15, 18.7, 26, 30, 64.4, 100];
const w = await p.evaluate(([a, b]) => window.ref.widths(a, b), [[...strings], sizes] as const);
/** Characters outside the Latin part of the two fonts come from whatever font the machine has. */
const covered =
  /^[\u0000-\u00ff\u0131\u0152\u0153\u02bb\u02bc\u02c6\u02da\u02dc\u2000-\u206f\u20ac\u2122\u2191\u2193\u2212\u2215]*$/;
write(
  'scene/widths.json',
  { sizes, faces: w.faces },
  w.rows.map((row, i) => ({ name: 's' + i, ...row, fallback: !covered.test(row.s) })),
);

// ---------- the built app: that it draws the same, and what dragging does ----------
const SIZE = { width: 1000, height: 700 };
const zoom = await open(
  app.url,
  async (q) => {
    await q.waitForSelector('html[data-ready]', { state: 'attached' });
    await q.click('#sblank');
    await q.evaluate(() => document.fonts.ready);
  },
  SIZE,
);
/* eslint-disable @typescript-eslint/no-explicit-any */
const Z = <T, A>(f: (z: any, a: A) => T, a: A) =>
  zoom.evaluate(([src, a]) => new Function('a', `return (${src})(window.__zoom, a)`)(a) as T, [
    f.toString(),
    a,
  ] as const);

for (const [diagram, go] of [
  ['sample', 'root'],
  ['sample', 'orders'],
  ['sample', 'ordersdb'],
  ['steered', 'root'],
  ['contents', 'root'],
  ['shapes', 'root'],
]) {
  await Z((z, d: DiagramData) => z.load(d), diagrams[diagram]);
  await Z((z, id: string) => z.go(id), go);
  await zoom.waitForTimeout(250);
  const theirs = await Z((z) => z.svg() as string, null);
  const ours: Drawn = await p.evaluate(([s, data]) => window.ref.draw(s as Spec, data as string), [
    { name: 'check', diagram, W: SIZE.width, H: SIZE.height, steps: [{ go }] },
    json(diagrams[diagram]),
  ] as const);
  if (theirs !== ours.svg) {
    writeFileSync(path.join(OUT, '../check-app.svg'), theirs);
    writeFileSync(path.join(OUT, '../check-page.svg'), ours.svg);
    throw new Error(
      `The app and the recording page draw ${diagram}/${go} differently. See check-app.svg and check-page.svg.`,
    );
  }
}

const flat = (d: DiagramData) => {
  const out: Record<string, unknown> = {};
  const visit = (n: DiagramData['root'], p: string | null, i: number) => {
    const { kids, ...rest } = n;
    out[n.id] = { ...rest, parent: p, index: i };
    kids.forEach((k, j) => visit(k, n.id, j));
  };
  visit(d.root, null, 0);
  for (const e of d.edges ?? []) out['arrow ' + e.id] = e;
  return out;
};
const drags: unknown[] = [];
const bases: Record<string, DiagramData> = {
  sample: sample(),
  steered: steered(),
  mixed1: diagrams.mixed1,
  mixed2: diagrams.mixed2,
  contents: diagrams.contents,
};
const goes: [string, string][] = [
  ['sample', 'root'],
  ['sample', 'orders'],
  ['sample', 'checkout'],
  ['sample', 'ordersdb'],
  ['steered', 'root'],
  ['mixed1', 'root'],
  ['mixed2', 'root'],
  ['contents', 'root'],
];
const rd = new Rng('drags');
for (let i = 0; drags.length < 60 && i < 200; i++) {
  const [diagram, go] = goes[i % goes.length];
  await Z((z, d: DiagramData) => z.load(d), bases[diagram]);
  await Z((z, id: string) => z.go(id), go);
  // Closed boxes move as soon as they are dragged. Look for one whose middle is clear of the bars.
  const at = await Z((z, id: string) => {
    const box = z.D.byId.get(id);
    return box.kids.map((k: any) => {
      const q = z.rect(k);
      return { id: k.id, kind: k.kind, x: q.x, y: q.y, w: q.w, h: q.h };
    });
  }, go);
  const usable = (at as { id: string; kind: string; x: number; y: number; w: number; h: number }[]).filter(
    (q) =>
      q.kind !== 'ink' &&
      q.w > 30 &&
      q.w < 330 &&
      q.h < 240 &&
      q.x + q.w / 2 > 40 &&
      q.x + q.w / 2 < 940 &&
      q.y + q.h / 2 > 90 &&
      q.y + q.h / 2 < 560,
  );
  if (!usable.length) continue;
  const q = rd.pick(usable),
    others = (at as typeof usable).filter((o) => o.id !== q.id),
    from: [number, number] = [Math.round(q.x + q.w / 2), Math.round(q.y + q.h / 2)],
    resize = i % 7 === 6,
    alt = i % 5 === 4;
  let to: [number, number];
  if (others.length && rd.chance(0.7)) {
    // Nearly level with another box, so that it snaps.
    const o = rd.pick(others),
      level = rd.chance(0.5);
    to = level
      ? [from[0] + rd.int(-120, 120), from[1] + Math.round(o.y - q.y) + rd.int(-8, 8)]
      : [from[0] + Math.round(o.x - q.x) + rd.int(-8, 8), from[1] + rd.int(-90, 90)];
  } else to = [from[0] + rd.int(-200, 200), from[1] + rd.int(-150, 150)];
  to = [Math.max(20, Math.min(980, to[0])), Math.max(70, Math.min(600, to[1]))];
  const start: [number, number] = resize ? [Math.round(q.x + q.w), Math.round(q.y + q.h)] : from;
  if (resize) to = [start[0] + rd.int(-40, 90), start[1] + rd.int(-30, 70)];
  if (Math.hypot(to[0] - start[0], to[1] - start[1]) < 8) continue;
  await Z((z, id: string) => z.select(id ? [z.D.byId.get(id)] : []), resize ? q.id : '');
  await zoom.waitForTimeout(20);
  const before = JSON.parse(await Z((z) => JSON.stringify(z.D), null)) as DiagramData;
  const camera = await Z((z) => ({ box: z.cam.f.id, x: z.cam.x, y: z.cam.y, k: z.cam.k }), null);
  if (alt) await zoom.keyboard.down('Alt');
  await zoom.mouse.move(...start);
  await zoom.mouse.down();
  await zoom.mouse.move((start[0] + to[0]) / 2, (start[1] + to[1]) / 2);
  await zoom.mouse.move(...to);
  await zoom.mouse.up();
  if (alt) await zoom.keyboard.up('Alt');
  const after = JSON.parse(await Z((z) => JSON.stringify(z.D), null)) as DiagramData;
  const was = flat(before),
    now = flat(after),
    changed = Object.fromEntries(Object.entries(now).filter(([k, v]) => !isDeepStrictEqual(v, was[k])));
  if (!isDeepStrictEqual(before, bases[diagram])) throw new Error('The diagram changed before a drag.');
  drags.push({
    name: `${i}-${diagram}-${go}${resize ? '-resize' : ''}${alt ? '-alt' : ''}`,
    diagram,
    go,
    W: SIZE.width,
    H: SIZE.height,
    camera,
    box: q.id,
    selected: resize ? [q.id] : [],
    from: start,
    to,
    alt,
    changed,
    removed: Object.keys(was).filter((k) => !now[k]),
  });
  // A second press soon after, at the same place, would count as a double click.
  await zoom.waitForTimeout(20);
}
write('scene/drags.json', {}, drags);

await browser.close();
pages.close();
app.close();
if (errors.length) throw new Error('Errors on the page: ' + errors.join('; '));
