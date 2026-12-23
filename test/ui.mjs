// Drives the editor in a real browser: node test/ui.mjs [folder for screenshots]. Build first.
// The groups do not depend on each other, so they run side by side. The speed measurement runs alone at the end.
import assert from 'node:assert';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { chromium } from 'playwright';
import { preview } from 'vite';

const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });
const server = await preview({ preview: { port: 0, host: '127.0.0.1' }, logLevel: 'error' });
const url = `http://127.0.0.1:${server.httpServer.address().port}/`;
const browser = await chromium.launch({ executablePath: process.env.CHROME || undefined, args: ['--no-sandbox'] });
let n = 0,
  bad = 0;

async function group(tests, { sample = true } = {}) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } }),
    p = await ctx.newPage(),
    errs = [];
  p.setDefaultTimeout(6000);
  p.on('pageerror', (e) => errs.push(e.message));
  const ready = () => p.waitForSelector('html[data-ready]', { state: 'attached' });
  await p.goto(url);
  await ready();
  if (sample) await p.click('#ssample');
  await p.waitForTimeout(150);
  const ok = async (name, f) => {
    n++;
    try {
      await f();
      console.log('ok   ' + name);
    } catch (e) {
      bad++;
      console.log(`FAIL ${name}: ${e.message.split('\n').slice(0, 12).join(' ')}`);
    }
  };
  const Z = (f, a) => p.evaluate(f, a);
  const center = (id) =>
    Z((i) => {
      const r = __zoom.rect(__zoom.id(i));
      return [r.x + r.w / 2, r.y + r.h / 2];
    }, id);
  const go = (id) =>
    Z((i) => {
      __zoom.select([]);
      __zoom.go(i);
    }, id);
  const drag = async (a, c, o = {}) => {
    await p.mouse.move(...a);
    await p.mouse.down();
    await p.mouse.move((a[0] + c[0]) / 2, (a[1] + c[1]) / 2, { steps: 4 });
    await p.mouse.move(...c, { steps: 4 });
    if (!o.hold) await p.mouse.up();
  };
  const count = () => Z(() => __zoom.D.byId.size),
    plain = () => Z(() => JSON.stringify(__zoom.D));
  const shot = (x) => out && p.screenshot({ path: `${out}/${x}.png` });
  await tests({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready });
  await ok('no errors on the page', async () => assert.deepEqual(errs, []));
  await ctx.close();
}
await Promise.all([
  group(
    async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
      await ok('first launch offers the start window; blank works; unsaved work is asked about', async () => {
        assert(await p.isVisible('#start'));
        await shot('start');
        await p.click('#sblank');
        assert.equal(await count(), 1);
        await p.waitForTimeout(60);
        await shot('blank');
        await p.keyboard.press('b');
        await drag([500, 300], [700, 450]);
        await p.keyboard.type('API');
        await p.keyboard.press('Enter');
        await p.keyboard.press('Control+n');
        await p.click('#ssample');
        assert(await p.isVisible('#unsaved'));
        await p.click('#unsaved button[value=cancel]');
        assert.equal(await count(), 2);
        await p.click('#ssample');
        await p.click('#unsaved button[value=no]');
        await p.waitForTimeout(100);
        assert((await count()) > 100);
        assert.equal(await p.isVisible('#start'), false);
      });
      await ok('a file from the first prototype opens', async () => {
        const old = {
          version: 2,
          root: {
            id: 'root',
            kind: 'system',
            name: 'Old one',
            w: 1000,
            h: 600,
            kids: [
              { id: 'a', kind: 'service', name: 'A', x: 10, y: 10, w: 100, h: 80 },
              { id: 'b', kind: 'service', name: 'B', x: 300, y: 10, w: 100, h: 80, kids: [] },
            ],
          },
          edges: [{ id: 'e', from: 'a', to: 'b', heads: 'both' }],
        };
        await p.setInputFiles('#file', { name: 'old.json', mimeType: '', buffer: Buffer.from(JSON.stringify(old)) });
        await p.waitForTimeout(200);
        assert.equal(await Z(() => __zoom.D.root.name), 'Old one');
        await p.setInputFiles('#file', { name: 'bad.json', mimeType: '', buffer: Buffer.from('{"a":1}') });
        await p.waitForTimeout(200);
        assert.match(await p.innerText('#toast'), /not a diagram/);
        assert.equal(await Z(() => __zoom.D.root.name), 'Old one');
      });
      await ok('dark theme', async () => {
        await p.click('#bmenu');
        await p.selectOption('#mtheme', 'dark');
        await p.keyboard.press('Escape');
        await p.setInputFiles('#file', {
          name: 'shop.izd',
          mimeType: '',
          buffer: readFileSync(new URL('../src/sample.json', import.meta.url)),
        });
        await p.waitForTimeout(200);
        assert.equal(await Z(() => getComputedStyle(document.body).backgroundColor), 'rgb(23, 21, 19)');
        await shot('dark');
      });
    },
    { sample: false },
  ),
  group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
    await ok('wheel zoom keeps the point under the cursor', async () => {
      const c = (await center('orders')).map(Math.round);
      const at = () =>
        Z(([x, y]) => {
          const q = __zoom.rect(__zoom.id('orders'));
          return [(x - q.x) / q.w, (y - q.y) / q.h];
        }, c);
      const u = await at();
      await p.mouse.move(...c);
      for (let i = 0; i < 6; i++) await p.mouse.wheel(0, -120);
      await p.waitForTimeout(80);
      const v = await at();
      assert(Math.hypot(u[0] - v[0], u[1] - v[1]) < 1e-6, JSON.stringify([u, v]));
    });
    await ok('double-click flies in and Esc comes back', async () => {
      await go('root');
      await p.mouse.dblclick(...(await center('pay')));
      await p.waitForTimeout(3000);
      assert.match(await p.innerText('#crumbs'), /Payments service/);
      await p.keyboard.press('Escape');
      await p.waitForTimeout(3000);
      assert.equal((await p.innerText('#crumbs')).trim(), 'Online shop');
    });
    await ok('drag moves a closed box; undo puts it back exactly', async () => {
      await go('root');
      const was = await plain(),
        c = await center('stripe');
      await drag(c, [c[0] + 60, c[1] + 45]);
      assert.notEqual(await plain(), was);
      await p.keyboard.press('Control+z');
      assert.equal(await plain(), was);
      await p.keyboard.press('Escape');
    });
    await ok('box drawn deep inside lands in the right box', async () => {
      await go('checkout');
      await p.keyboard.press('b');
      const r = await Z(() => __zoom.rect(__zoom.id('checkout')));
      await drag([r.x + 60, r.y + r.h - 190], [r.x + 210, r.y + r.h - 80]);
      await p.keyboard.type('Fraud check');
      await p.keyboard.press('Enter');
      assert.deepEqual(await Z(() => [__zoom.S[0].name, __zoom.D.up(__zoom.S[0]).id, __zoom.S[0].kind]), [
        'Fraud check',
        'checkout',
        'class',
      ]);
      await shot('drawn');
    });
    await ok('arrow tool joins two boxes and takes a label', async () => {
      await p.keyboard.press('Escape');
      const id = await Z(() => __zoom.id('checkout').kids.at(-1).id),
        e = await Z(() => __zoom.D.edges.length);
      await p.keyboard.press('a');
      await drag(await center(id), await center('PayClient'));
      await p.keyboard.type('asks');
      assert.equal(await Z(() => __zoom.D.edges.length), e + 1);
      assert.equal(await Z(() => __zoom.edge.label), 'asks');
      await shot('arrow');
    });
    await ok('text and pen work at depth', async () => {
      await p.keyboard.press('Escape');
      await p.keyboard.press('Escape');
      const r = await Z(() => __zoom.rect(__zoom.id('checkout'))),
        c = await count();
      await p.keyboard.press('t');
      await p.mouse.click(r.x + r.w - 190, r.y + r.h - 150);
      await p.keyboard.type('Ask Sam about this');
      await p.keyboard.press('Enter');
      await p.keyboard.press('Escape');
      await p.keyboard.press('p');
      await drag([r.x + r.w - 200, r.y + r.h - 100], [r.x + r.w - 60, r.y + r.h - 60]);
      await p.keyboard.press('v');
      assert.equal(await count(), c + 2);
      await shot('ink');
    });
  }),
  group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
    await ok('shape dragged from the library lands under the cursor', async () => {
      await go('root');
      const s = await p.locator('#shapes button', { hasText: 'Cache' }).first();
      await s.scrollIntoViewIfNeeded();
      const q = await s.boundingBox();
      await drag([q.x + 20, q.y + 20], [340, 600]);
      const v = await Z(() => [__zoom.S[0].name, __zoom.D.up(__zoom.S[0]).id]);
      assert.deepEqual(v, ['Cache', 'root']);
      await shot('cache');
    });
    await ok('clicking a shape places it once', async () => {
      const c = await count();
      await p.locator('#shapes button', { hasText: 'Queue' }).first().click();
      assert.equal(await count(), c + 1);
      await p.keyboard.press('Delete');
      assert.equal(await count(), c);
    });
    await ok('dragging into another open box re-homes it at the same size on screen', async () => {
      await go('orders');
      const a = await Z(() => __zoom.rect(__zoom.id('history')));
      const wide = await Z(() => {
        __zoom.select([]);
        return __zoom.rect(__zoom.id('orders'));
      });
      await drag([a.x + a.w / 2, a.y + a.h / 2], [wide.x + wide.w + 90, a.y + a.h / 2]);
      const v = await Z(() => [__zoom.D.up(__zoom.id('history')).id, __zoom.rect(__zoom.id('history')).w]);
      assert.equal(v[0], 'root');
      assert(Math.abs(v[1] - a.w) < 0.5);
      await p.keyboard.press('Control+z');
      assert.equal(await Z(() => __zoom.D.up(__zoom.id('history')).id), 'orders');
    });
    await ok('duplicate, wrap in a boundary, unwrap', async () => {
      await go('orders');
      await p.mouse.click(...(await center('outbox')));
      const c = await count();
      await p.keyboard.press('Control+d');
      const after = await count();
      assert(after > c + 1);
      await p.keyboard.press('Control+g');
      await p.keyboard.type('Zone');
      await p.keyboard.press('Enter');
      assert.equal(await count(), after + 1);
      await shot('group');
      await p.keyboard.press('Control+g');
      assert.equal(await count(), after);
      await p.keyboard.press('Delete');
      assert.equal(await count(), c);
    });
    await ok('deleting a box removes its arrows; undo restores both', async () => {
      await go('root');
      const was = await plain();
      await p.mouse.click(...(await center('orders')));
      await p.keyboard.press('Delete');
      assert.equal(await Z(() => __zoom.D.edges.some((e) => e.from === 'OrdersCtl' || e.to === 'OrdersCtl')), false);
      await p.keyboard.press('Control+z');
      assert.deepEqual(JSON.parse(await plain()), JSON.parse(was));
    });
    await ok('find jumps to a nested item', async () => {
      await p.keyboard.press('Control+k');
      await p.keyboard.type('stockledger');
      await p.keyboard.press('Enter');
      await p.waitForTimeout(3200);
      assert.match(await p.innerText('#crumbs'), /StockLedger/);
    });
  }),
  group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
    await ok('Excalidraw library and SVG import', async () => {
      const lib = {
        type: 'excalidrawlib',
        version: 2,
        libraryItems: [
          {
            name: 'Robot <b>',
            elements: [
              {
                type: 'rectangle',
                x: 0,
                y: 0,
                width: 80,
                height: 60,
                strokeColor: '#1e1e1e',
                backgroundColor: '#ffc9c9',
                strokeWidth: 2,
              },
              { type: 'ellipse', x: 20, y: 20, width: 10, height: 10, strokeColor: '#000' },
              {
                type: 'arrow',
                x: 0,
                y: 80,
                width: 80,
                height: 0,
                points: [
                  [0, 0],
                  [80, 0],
                ],
                strokeColor: '#e03131',
              },
              { type: 'text', x: 5, y: 40, width: 60, height: 20, text: 'a<b', fontSize: 14, strokeColor: '#000' },
            ],
          },
        ],
      };
      await p.setInputFiles('#iconfile', [
        { name: 'x.excalidrawlib', mimeType: '', buffer: Buffer.from(JSON.stringify(lib)) },
        {
          name: 'dot.svg',
          mimeType: 'image/svg+xml',
          buffer: Buffer.from(
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="teal"/></svg>',
          ),
        },
      ]);
      await p.waitForTimeout(300);
      assert.equal(await Z(() => Object.keys(__zoom.D.assets).length), 2);
      await go('root');
      await p.locator('#shapes button', { hasText: 'Robot' }).click();
      await p.waitForTimeout(300);
      await shot('icons');
      await p.keyboard.press('Delete');
    });
    await ok('icon search and changing a box icon', async () => {
      await go('root');
      await p.mouse.click(...(await center('stripe')));
      await p.click('#bicon');
      await p.fill('#lq', 'landmark');
      await p.locator('#shapes button', { hasText: 'Landmark' }).first().click();
      assert.equal(await Z(() => __zoom.id('stripe').icon), 'landmark');
      await p.fill('#lq', '');
    });
    await ok('copy and paste at a different depth keeps the screen size', async () => {
      await go('root');
      const c = await center('stripe');
      await p.mouse.click(...c);
      await p.keyboard.press('Escape');
      await p.mouse.click(...c);
      const w = await Z(() => __zoom.rect(__zoom.id('stripe')).w);
      await Z(() => {
        const d = new DataTransfer();
        window.dispatchEvent(new ClipboardEvent('copy', { clipboardData: d, bubbles: true }));
        window._d = d.getData('text/plain');
      });
      await go('checkout');
      const r = await Z(() => __zoom.rect(__zoom.id('checkout')));
      await p.mouse.move(r.x + 110, r.y + r.h - 120);
      await Z(() => {
        const d = new DataTransfer();
        d.setData('text/plain', window._d);
        window.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true }));
      });
      const v = await Z(() => [__zoom.D.up(__zoom.S[0]).id, __zoom.rect(__zoom.S[0]).w]);
      assert.equal(v[0], 'checkout');
      assert(Math.abs(v[1] - w) < 0.5);
      await p.keyboard.press('Delete');
    });
    await ok('work is kept across a reload', async () => {
      await p.waitForTimeout(700);
      const was = await plain();
      await p.reload();
      await ready();
      assert.equal(await plain(), was);
    });
    await ok('undo all the way back, then redo all the way forward', async () => {
      await go('checkout');
      await p.keyboard.press('b');
      await drag([500, 600], [600, 670]);
      await p.keyboard.press('Escape');
      const a = await plain();
      let k = 0;
      while (!(await p.isDisabled('#undo')) && k < 200) {
        await p.click('#undo');
        k++;
      }
      while (!(await p.isDisabled('#redo'))) await p.click('#redo');
      assert.deepEqual(JSON.parse(await plain()), JSON.parse(a));
    });
    await ok('120 levels deep stays exact', async () => {
      const v = await Z(async () => {
        const root = { id: 'root', kind: 'system', name: 'deep', desc: '', code: '', w: 1000, h: 700, kids: [] };
        let c = root;
        for (let i = 1; i <= 120; i++) {
          const q = {
            id: 'd' + i,
            kind: 'component',
            name: 'Level ' + i,
            desc: '',
            code: '',
            x: 300.123,
            y: 210.7,
            w: 333.3,
            h: 240,
            kids: [],
          };
          c.kids.push(q);
          c = q;
        }
        __zoom.load({ root, edges: [] });
        __zoom.go('d120');
        const a = __zoom.rect(__zoom.id('d120'));
        __zoom.go('root');
        await __zoom.fly(__zoom.id('d30'));
        const f = __zoom.rect(__zoom.id('d30'));
        __zoom.go('d30');
        const g = __zoom.rect(__zoom.id('d30'));
        return { a, f, g, zoom: document.getElementById('zoom').textContent };
      });
      assert(Math.abs(v.f.x - v.g.x) < 0.01 && Math.abs(v.f.w - v.g.w) < 0.01, JSON.stringify(v));
      assert(v.a.w > 300 && v.a.w < 1300);
      await Z(() => __zoom.go('d120'));
      await p.mouse.move(700, 400);
      await p.mouse.wheel(0, -100);
      await p.waitForTimeout(80);
      await shot('deep');
      console.log('     zoom shown: ' + (await p.innerText('#zoom')));
    });
  }),
  group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
    await ok('tidy lays out a level without overlaps, as one undo step', async () => {
      await go('orders');
      const was = await plain();
      await Z(() => {
        const kids = __zoom.id('orders').kids;
        __zoom.change(kids.map((k) => ({ t: 'set', id: k.id, v: { x: 300, y: 200 } })));
      });
      await p.click('#btidy');
      const v = await Z(() => {
        const n = { ...__zoom.id('orders') },
          H = (1000 * n.h) / n.w;
        n.kids = n.kids.filter((k) => !['note', 'text', 'ink'].includes(k.kind));
        let hits = 0,
          out = 0;
        for (const a of n.kids) {
          if (a.x < 0 || a.y < 60 || a.x + a.w > 1000 || a.y + a.h > H) out++;
          for (const b of n.kids)
            if (a.id < b.id && a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) hits++;
        }
        return { hits, out };
      });
      assert.deepEqual(v, { hits: 0, out: 0 });
      await shot('tidy');
      await p.keyboard.press('Control+z');
      await p.keyboard.press('Control+z');
      assert.equal(await plain(), was);
      await go('root');
      await p.keyboard.press('Shift+T');
      await p.keyboard.press('0');
      await p.waitForTimeout(900);
      await shot('tidy-root');
      await p.keyboard.press('Control+z');
      assert.equal(await plain(), was);
    });
    await ok('add a level above keeps everything, and undoes in one step', async () => {
      await go('root');
      const was = await plain(),
        before = await count();
      await p.click('#bmenu');
      await p.click('#mabove');
      await p.waitForTimeout(1500);
      const v = await Z(() => ({
        n: __zoom.D.root.kids.length,
        kind: __zoom.D.root.kids[0].kind,
        name: __zoom.D.root.kids[0].name,
        up: __zoom.D.up(__zoom.id('orders')).name,
      }));
      assert.deepEqual(v, { n: 1, kind: 'system', name: 'Online shop', up: 'Online shop' });
      assert.equal(await count(), before + 1);
      await shot('above');
      await p.keyboard.press('Control+z');
      assert.equal(await plain(), was);
    });
    await ok('pulling a dot into empty space makes a joined box', async () => {
      await p.keyboard.press('Escape');
      await go('root');
      await Z(() => __zoom.select(__zoom.id('shopper')));
      await p.waitForTimeout(60);
      const r = await Z(() => __zoom.rect(__zoom.id('shopper'))),
        c = await count(),
        e = await Z(() => __zoom.D.edges.length);
      await drag([r.x + r.w / 2, r.y + r.h + 16], [r.x + r.w / 2 + 4, r.y + r.h + 190]);
      await p.keyboard.type('Guest');
      await p.keyboard.press('Enter');
      assert.equal(await count(), c + 1);
      assert.equal(await Z(() => __zoom.D.edges.length), e + 1);
      assert.equal(await Z(() => __zoom.S[0].name), 'Guest');
      await p.waitForTimeout(60);
      await shot('pulled');
      await p.keyboard.press('Control+z');
      await p.keyboard.press('Control+z');
      assert.equal(await count(), c);
    });
    await ok('arrow ends can be set, and the direction can be swapped', async () => {
      await go('root');
      await p.keyboard.press('Escape');
      await Z(() =>
        __zoom.select(
          [],
          __zoom.D.edges.find((e) => e.label === 'browses'),
        ),
      );
      await p.selectOption('#etail', 'zero-many');
      await p.selectOption('#ehead', 'one');
      await p.waitForTimeout(60);
      await shot('ends');
      await p.click('#eswap');
      assert.deepEqual(
        await Z(() => {
          const { from, to, tail, head } = __zoom.edge;
          return { from, to, tail, head };
        }),
        { from: 'cat', to: 'mobile', tail: 'zero-many', head: 'one' },
      );
      for (let i = 0; i < 3; i++) await p.click('#undo');
    });
    await ok('lining up and spacing', async () => {
      await Z(() => __zoom.select(['web', 'mobile', 'events'].map(__zoom.id)));
      await p.click('#aligns button >> nth=0');
      assert.equal(new Set(await Z(() => __zoom.S.map((n) => n.x))).size, 1);
      await p.click('#undo');
    });
    await ok('outline opens, jumps and follows', async () => {
      await p.keyboard.press('Escape');
      await p.click('#btree');
      await p.waitForTimeout(100);
      await p.locator('#rows .name', { hasText: 'Orders service' }).click();
      await p.waitForTimeout(1500);
      assert.match(await p.innerText('#crumbs'), /Orders service/);
      assert((await p.locator('#rows .name', { hasText: 'Checkout' }).count()) > 0);
      await shot('outline');
      await p.click('#blib');
    });
    await ok('right-click menu', async () => {
      await Z(() => __zoom.select([]));
      await go('root');
      await p.mouse.click(...(await center('stripe')), { button: 'right' });
      await shot('context');
      const c = await count();
      await p.locator('#ctx button', { hasText: 'Duplicate' }).click();
      assert.equal(await count(), c + 1);
      await p.keyboard.press('Control+z');
      assert.equal(await count(), c);
    });
  }),
  group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
    await ok("SQL becomes an ERD with keys, crow's feet and allowed values", async () => {
      const sql = readFileSync(new URL('./shop.sql', import.meta.url), 'utf8');
      await go('root');
      await p.click('#bmenu');
      await p.click('#msql');
      await p.fill('#sqltext', 'nothing here');
      await p.click('#sqlgo');
      assert.match(await p.innerText('#sqlerr'), /No CREATE TABLE/);
      await p.fill('#sqlname', 'Warehouse');
      await p.fill('#sqltext', sql);
      await p.click('#sqlgo');
      await p.waitForTimeout(2600);
      const v = await Z(() => {
        const db = __zoom.D.root.kids.at(-1),
          T = (n) => db.kids.find((t) => t.name === n);
        const e = __zoom.D.edges.filter((e) => __zoom.D.inside(__zoom.id(e.from), db));
        return {
          name: db.name,
          tables: db.kids.length,
          edges: e.length,
          ends: e.map((e) => e.tail + '>' + e.head).sort(),
          states: T('orders')
            .kids.find((c) => c.name === 'status')
            .kids.map((s) => s.name),
        };
      });
      assert.deepEqual(v, {
        name: 'Warehouse',
        tables: 7,
        edges: 7,
        ends: [
          'zero-many>one',
          'zero-many>one',
          'zero-many>one',
          'zero-many>one',
          'zero-many>one',
          'zero-many>zero-one',
          'zero-one>one',
        ],
        states: ['new', 'paid', 'shipped', 'returned'],
      });
      await shot('erd');
      await p.keyboard.press('Control+z');
      assert.equal(await Z(() => __zoom.D.root.kids.some((k) => k.name === 'Warehouse')), false);
    });
    await ok('a very small window does not lose the view', async () => {
      const k = () => Z(() => __zoom.cam.k);
      await p.keyboard.press('Escape');
      await p.keyboard.press('0');
      await p.waitForTimeout(1200);
      const size = p.viewportSize();
      for (const s of [{ width: 300, height: 100 }, size]) {
        await p.setViewportSize(s);
        await p.waitForTimeout(200);
        assert((await k()) > 0);
      }
    });
    await ok('SVG export is well formed and shows what is on screen', async () => {
      await go('ordersdb');
      const svg = await Z(() => {
        const t = __zoom.svg();
        const d = new DOMParser().parseFromString(t, 'image/svg+xml');
        return {
          t,
          bad: !!d.querySelector('parsererror'),
          texts: [...d.querySelectorAll('text')].map((x) => x.textContent),
        };
      });
      assert.equal(svg.bad, false);
      assert(svg.texts.includes('Orders database'));
      assert(svg.texts.length > 15);
      if (out) {
        writeFileSync(`${out}/export.svg`, svg.t);
        await shot('export-canvas');
        const q = await ctx.newPage();
        await q.goto(`file://${out}/export.svg`);
        await q.screenshot({ path: `${out}/export-svg.png` });
        await q.close();
      }
    });
  }),
]);
await group(async ({ ctx, p, ok, Z, center, go, drag, count, plain, shot, ready }) => {
  await ok('100,000 boxes: frame times', async () => {
    const v = await Z(async () => {
      const t = performance.now();
      const d = __zoom.stress();
      __zoom.load(d);
      const loaded = performance.now() - t,
        times = [];
      let last = 0,
        frames = [];
      const tick = (q) => {
        if (last) frames.push(q - last);
        last = q;
        times.push(__zoom.stats.ms);
        run && requestAnimationFrame(tick);
      };
      let run = true;
      requestAnimationFrame(tick);
      for (const id of ['b1', 'b5', 'b30', 'root', 'b90000', 'root']) await __zoom.fly(__zoom.id(id));
      run = false;
      times.sort((a, b) => a - b);
      frames.sort((a, b) => a - b);
      const q = (l, f) => +l[Math.floor(l.length * f)].toFixed(1);
      return {
        boxes: __zoom.D.byId.size,
        loadMs: Math.round(loaded),
        drawMedian: q(times, 0.5),
        draw95: q(times, 0.95),
        drawMax: +times.at(-1).toFixed(1),
        frameMedian: q(frames, 0.5),
        frame95: q(frames, 0.95),
      };
    });
    console.log('     ' + JSON.stringify(v));
    await shot('stress');
    assert(v.boxes > 1e5);
    assert(v.draw95 < 33);
  });
});
console.log(`${n - bad} of ${n} passed`);
await browser.close();
await server.close();
process.exit(bad ? 1 : 0);
