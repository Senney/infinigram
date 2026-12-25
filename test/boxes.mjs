// Checks what each type of box and each shape does when a person works with it: node test/boxes.mjs. Build first.
// What happened is compared with test/looks/boxes.json. After a change that is meant to be noticed, run it with
// UPDATE=1 and read through what changed in that file.
import assert from 'node:assert';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { finish, group } from './harness.mjs';
import { KINDS, SHAPES, box, diagram } from './scenes.mjs';

const file = new URL('./looks/boxes.json', import.meta.url);
const was = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {},
  now = {};
const same = (name, what) => {
  const got = JSON.parse(JSON.stringify(what));
  now[name] = got;
  if (!process.env.UPDATE) assert.deepEqual(got, was[name]);
};

/** Opens a diagram with one unit as one pixel. The left panel is closed first, so all of the canvas is free. */
const open = (p, d) =>
  p.evaluate((d) => {
    __zoom.go(__zoom.D.root.id); // ends a flight that is still on its way
    __zoom.load(d);
    __zoom.look({ f: __zoom.D.root, x: 540, y: 340, k: 1 });
    __zoom.render();
  }, d);
const setUp = async (p) => {
  await p.click('#blib');
  await p.waitForTimeout(100);
};
const state = (p) =>
  p.evaluate(() => ({
    boxes: __zoom.D.byId.size,
    chosen: __zoom.S.map(({ kind, name, shape, icon, w, h, fs, id }) => ({
      kind,
      name,
      ...(shape ? { shape } : {}),
      ...(icon ? { icon } : {}),
      ...(fs ? { fs: Math.round(fs) } : {}),
      size: [w, h].map(Math.round),
      in: __zoom.D.up(__zoom.id(id)).name,
    })),
  }));
const middle = (p, id) =>
  p.evaluate((i) => {
    const r = __zoom.rect(__zoom.id(i)),
      c = document.getElementById('c').getBoundingClientRect();
    return [c.x + r.x + r.w / 2, c.y + r.y + r.h / 2];
  }, id);
const corner = (p, id) =>
  p.evaluate((i) => {
    const r = __zoom.rect(__zoom.id(i)),
      c = document.getElementById('c').getBoundingClientRect();
    return [c.x + r.x + r.w, c.y + r.y + r.h];
  }, id);

/** All that can be done to one closed box. */
async function tryOut(p, drag, kind, more = {}) {
  const got = {},
    [w, h] = [150, kind === 'field' || kind === 'method' || kind === 'column' ? 40 : 110],
    make = () => diagram([box(kind, 400, 300, w, h, { id: 'one', name: 'One', desc: 'Words', ...more })]);
  // Ink is only there where its line is.
  const press = async (o) => {
    const [x, y] = await middle(p, 'one');
    if (kind !== 'ink') return p.mouse.click(x, y, o);
    const [r, b] = await corner(p, 'one');
    return p.mouse.click(r - w + 1, b - h + 1, o);
  };
  await open(p, make());
  await press();
  got.click = await p.evaluate(() => ({
    chosen: __zoom.S.length,
    panel: ['one', 'arrow', 'many', 'fly', 'bicon', 'bdup'].filter((i) => document.getElementById(i).offsetParent),
    type: document.getElementById('one').offsetParent ? document.getElementById('fkind').value : null,
  }));
  await p.waitForTimeout(400); // not a double-click
  await press({ button: 'right' });
  got.menu = await p.locator('#ctx button').evaluateAll((l) => l.map((b) => b.firstChild.textContent));
  await p.keyboard.press('Escape');

  await open(p, make());
  await p.evaluate(() => (__zoom.select(__zoom.id('one')), __zoom.render()));
  const c = await corner(p, 'one');
  await drag(c, [c[0] + 60, c[1] + 10]);
  got.resized = (await state(p)).chosen.map((n) => [...n.size, ...(n.fs ? [n.fs] : [])])[0] ?? null;

  await open(p, make());
  await p.evaluate(() => (__zoom.select(__zoom.id('one')), __zoom.render()));
  const m = await middle(p, 'one');
  await drag([m[0] + w / 2 + 16, m[1]], [m[0] + 330, m[1] + 4]);
  if (await p.isVisible('#edit')) await p.keyboard.press('Escape');
  got.pulled = await state(p);
  got.pulled.arrows = await p.evaluate(() => __zoom.D.edges.length);

  await open(p, make());
  await p.evaluate(() => (__zoom.select(__zoom.id('one')), __zoom.render()));
  await p.focus('#c');
  await p.keyboard.press('F2');
  got.renames = await p.isVisible('#edit');
  if (got.renames) {
    await p.keyboard.type('Now two');
    await p.keyboard.press('Shift+Enter');
    if (await p.isVisible('#edit')) {
      await p.keyboard.type('lines');
      await p.keyboard.press('Enter');
    }
    got.renamed = (await state(p)).chosen[0];
  }

  await open(p, make());
  await p.mouse.click(1200, 740);
  await p.waitForTimeout(400);
  const [x, y] = kind === 'ink' ? (await corner(p, 'one')).map((v, i) => v - [w, h][i] + 1) : await middle(p, 'one');
  await p.mouse.dblclick(x, y);
  await p.waitForTimeout(kind === 'ink' ? 200 : 60);
  got.doubleClick = (await p.isVisible('#edit')) ? 'renames' : 'flies or nothing';
  if (await p.isVisible('#edit')) await p.keyboard.press('Escape');
  else {
    await p.waitForTimeout(2200);
    got.doubleClick = 'in ' + (await p.innerText('#crumbs')).trim().split('\n').at(-1);
  }

  await open(p, diagram([box(kind, 200, 150, 700, 480, { id: 'one', name: 'One', ...more, icon: undefined })]));
  await p.focus('#c');
  await p.keyboard.press('b');
  await drag([480, 420], [620, 520]);
  if (await p.isVisible('#edit')) await p.keyboard.press('Enter');
  got.drawnInside = (await state(p)).chosen;
  await p.keyboard.press('Escape');
  await p.keyboard.press('v');
  return got;
}

const half = Math.ceil(KINDS.length / 2);
await Promise.all([
  ...[KINDS.slice(0, half), KINDS.slice(half)].map((some) =>
    group(async ({ p, ok, drag }) => {
      await setUp(p);
      for (const kind of some)
        await ok(`what a ${kind} does`, async () => same('type ' + kind, await tryOut(p, drag, kind)));
    }),
  ),
  group(async ({ p, ok, drag }) => {
    await setUp(p);
    for (const shape of SHAPES)
      await ok(`what the shape ${shape} does`, async () =>
        same('shape ' + shape, await tryOut(p, drag, 'component', { shape, icon: 'server' })),
      );
  }),
  group(async ({ p, ok }) => {
    await ok('everything in the library is placed as before', async () => {
      await open(p, diagram([]));
      const tiles = p.locator('#shapes .tiles button'),
        got = {};
      for (let i = 0; i < (await tiles.count()); i++) {
        await tiles.nth(i).click();
        const { color, ...n } = await p.evaluate(() => {
          const { kind, shape, icon, color, w, h } = __zoom.S[0];
          return { kind, shape, icon, color, size: [w, h].map(Math.round).join(' by ') };
        });
        got[`${i} ${await tiles.nth(i).innerText()}`] = Object.values({ ...n, color })
          .filter(Boolean)
          .join(', ');
        await p.keyboard.press('Control+z');
      }
      same('library', got);
    });
    await ok('the type list, and changing a type', async () => {
      await open(p, diagram([box('service', 100, 100, 200, 150, { id: 'one' })]));
      await p.evaluate(() => __zoom.select(__zoom.id('one')));
      same('type list', await p.locator('#fkind option').evaluateAll((l) => l.map((o) => `${o.value}: ${o.text}`)));
      await p.selectOption('#fkind', 'table');
      assert.equal(await p.evaluate(() => __zoom.id('one').kind), 'table');
    });
    await ok('ink, text and notes are not listed in the outline, but can be found', async () => {
      await open(
        p,
        diagram(KINDS.map((k, i) => box(k, (i % 5) * 200, Math.floor(i / 5) * 180, 150, 110, { name: 'My ' + k }))),
      );
      await p.click('#btree');
      await p.waitForTimeout(150);
      same('outline', await p.locator('#rows .name').allInnerTexts());
      await p.keyboard.press('Control+k');
      await p.fill('#q', 'my');
      same('found', await p.locator('#hits button').allInnerTexts());
    });
    await ok('tidy leaves notes beside their boxes, and lays rows out in one column', async () => {
      const laid = async (host, kids) => {
        await open(p, diagram([box(host, 100, 80, 800, 600, { id: 'host', kids })]));
        await p.evaluate(() => __zoom.edit.tidy());
        await p.evaluate(() => (__zoom.go('host'), __zoom.select([]), __zoom.edit.tidy()));
        return p.evaluate(() =>
          __zoom.id('host').kids.map((k) => [k.kind, k.x, k.y, k.w, k.h].map((v) => (v.toFixed ? Math.round(v) : v))),
        );
      };
      same('tidy', {
        service: await laid('service', [
          ...['component', 'component', 'group', 'queue'].map((k, i) => box(k, i * 90, 100 + i * 60, 260, 180)),
          ...['note', 'text', 'ink'].map((k, i) => box(k, 40 + i * 300, 560, 120, 80)),
        ]),
        table: await laid(
          'table',
          [3, 1, 2].map((v) => box('column', 40, v * 130, 900, 60, { name: 'c' + v })),
        ),
        database: await laid(
          'database',
          [1, 2, 3].map((v) => box('table', v * 80, v * 60, 200, 160)),
        ),
      });
    });
  }),
]);
if (process.env.UPDATE)
  writeFileSync(file, JSON.stringify(Object.fromEntries(Object.entries(now).sort()), null, 1) + '\n');
await finish();
