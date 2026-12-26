// The checks of the page inside an exported HTML file, in a real browser:
// node crates/page/tests/page.mjs [folder for screenshots]
// Builds the parts and the export example first, or with BUILT=1 uses crates/page/dist and what `cargo test` built. Needs Playwright and its Chromium (or CHROME).
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { gunzipSync } from 'node:zlib';

const here = path.dirname(fileURLToPath(import.meta.url)),
  root = path.resolve(here, '../../..');
const { chromium } = createRequire(path.join(root, 'package.json'))('playwright');
const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });
const tmp = mkdtempSync(path.join(os.tmpdir(), 'page-test-'));
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: 'pipe' });
const built = process.env.BUILT === '1';
const parts = built ? path.join(here, '../dist') : path.join(tmp, 'parts');
if (!built) run('node', [path.join(here, '../build.mjs'), parts]);
const make = (diagram, name, start) => {
  const source = path.join(tmp, name + '.izd'),
    file = path.join(tmp, name + '.html');
  writeFileSync(source, JSON.stringify(diagram));
  const args = [parts, source, file, ...(start ? [start] : [])];
  if (built) run(path.join(root, 'target/debug/examples/export'), args);
  else run('cargo', ['run', '-q', '-p', 'infinigram-page', '--release', '--example', 'export', '--', ...args]);
  return file;
};

// The sample, with a picture in use, one that is not, and a name that tries to get out.
const nasty = `</script><script>window.bad=1</script><!-- "Tom" & $&`;
const original = JSON.parse(readFileSync(path.join(root, 'assets/sample.json'), 'utf8'));
const src =
  'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>');
original.assets = { used: { name: 'Used', src }, spare: { name: 'Private spare', src } };
const walk = (n, f) => (f(n), n.kids.forEach((k) => walk(k, f)));
walk(original.root, (n) => n.id === 'stripe' && Object.assign(n, { img: 'used', desc: 'Zürich, 東京 🙂' }));
original.root.name = nasty;
const file = make(original, 'diagram');

const browser = await chromium.launch({
  executablePath: process.env.CHROME || undefined,
  args: ['--no-sandbox', '--font-render-hinting=none'],
});
let n = 0,
  bad = 0;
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
async function open(target, options = {}) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, offline: true, ...options }),
    v = await ctx.newPage(),
    asked = [],
    errs = [];
  v.setDefaultTimeout(6000);
  v.on('request', (r) => r.url().startsWith('data:') || asked.push(r.url()));
  v.on('pageerror', (e) => errs.push(e.message));
  v.on('console', (m) => m.type() === 'error' && errs.push(m.text()));
  await v.goto(pathToFileURL(target).href);
  await v.waitForSelector('html[data-ready]', { state: 'attached' });
  await v.waitForTimeout(200);
  const V = (f, a) => v.evaluate(f, a),
    rect = (id) => V((i) => __zoom.rect(__zoom.id(i)), id),
    middle = async (id) => {
      const r = await rect(id);
      return [r.x + r.w / 2, r.y + r.h / 2];
    },
    state = () => V(() => __zoom.state()),
    crumbs = () => v.innerText('#crumbs'),
    shot = (x) => out && v.screenshot({ path: `${out}/${x}.png` });
  return { ctx, v, V, rect, middle, state, crumbs, shot, asked, errs };
}

{
  const { ctx, v, V, rect, middle, state, crumbs, shot, asked, errs } = await open(file);
  await ok('the file opens offline, on its own, with everything in it', async () => {
    assert.equal(await v.title(), nasty);
    assert.equal(await V(() => window.bad), undefined);
    const d = (await state()).diagram;
    const strip = (t) => JSON.parse(JSON.stringify(t));
    assert.deepEqual(d.root, strip(original.root));
    assert.deepEqual(d.edges, original.edges);
    assert.deepEqual(Object.keys(d.assets), ['used']);
    assert(await V(() => [...document.fonts].filter((f) => f.status === 'loaded').length >= 4));
    await shot('html');
  });
  await ok('only the icons and pictures in use are in the file', async () => {
    const html = readFileSync(file, 'utf8');
    const block = (id) =>
      gunzipSync(Buffer.from(new RegExp(`id="${id}"[^>]*>([^<]*)<`).exec(html)[1], 'base64')).toString();
    assert(!block('diagram').includes('Private spare'));
    const icons = block('icons');
    assert(icons.includes('shopping-cart\t') && !icons.includes('a-arrow-down'));
    assert(html.includes("'wasm-unsafe-eval'") && !html.includes("'unsafe-eval'"));
  });
  await ok('the security rule stops other scripts, eval and the network', async () => {
    const got = await V(async () => {
      const r = [];
      document.body.append(Object.assign(document.createElement('script'), { textContent: 'window.bad=2' }));
      r.push(window.bad);
      r.push(await fetch('https://example.com/').then(() => 'sent', () => 'refused'));
      return r;
    });
    assert.deepEqual(got, [undefined, 'refused']);
    asked.length = 1; // the refusals above are meant to be reported
    errs.length = 0;
  });
  await ok('in the file, you can zoom, fly, step out and find', async () => {
    const was = (await rect('orders')).w;
    await v.mouse.move(...(await middle('orders')));
    await v.mouse.wheel(0, -200);
    await v.waitForTimeout(80);
    assert((await rect('orders')).w > was * 1.3);
    await v.click('#home');
    await v.waitForTimeout(1500);
    await v.mouse.dblclick(...(await middle('pay')));
    await v.waitForTimeout(3000);
    assert.match(await crumbs(), /Payments service/);
    await v.keyboard.press('Escape');
    await v.waitForTimeout(3000);
    assert.equal((await crumbs()).trim(), nasty);
    await v.keyboard.press('Control+k');
    await v.keyboard.type('stockledger');
    await v.keyboard.press('Enter');
    await v.waitForTimeout(3200);
    assert.match(await crumbs(), /StockLedger/);
    await shot('html-inside');
    await v.click('#home');
    await v.waitForTimeout(3000);
  });
  await ok('in the file, a click shows details and the outline jumps', async () => {
    await v.mouse.click(...(await middle('stripe')));
    assert.equal(await v.innerText('#name'), 'Card provider');
    assert.equal(await v.innerText('#desc'), 'Zürich, 東京 🙂');
    await shot('html-details');
    await v.keyboard.press('Escape');
    assert.equal(await v.isVisible('#panel'), false);
    await v.click('#btree');
    await v.locator('#rows .name', { hasText: 'Orders service' }).click();
    await v.waitForTimeout(1800);
    assert.match(await crumbs(), /Orders service/);
    assert.match(await v.innerText('#links'), /Inbound/);
    assert.equal(await v.innerText('#blinks'), '1 inbound, 2 outbound');
    await v.locator('#links button').first().click();
    await v.waitForTimeout(2600);
    assert.deepEqual((await state()).selected, ['web_checkout']);
    assert.equal(await v.locator('#rows [aria-selected=true]').count(), 1);
    await v.locator('#links button', { hasText: 'places orders' }).first().click();
    await v.waitForTimeout(2600);
    assert.deepEqual((await state()).selected, ['OrdersCtl']);
    await v.locator('#rows .twist[aria-label^="Close "]').first().click();
    await v.waitForTimeout(100);
    assert.equal(await v.locator('#rows [role=treeitem]').count(), 1);
    await v.click('#theme');
    await v.waitForTimeout(100);
    assert.equal(await V(() => getComputedStyle(document.body).backgroundColor), 'rgb(23, 21, 19)');
    await shot('html-outline');
    await v.click('#btree');
  });
  await ok('the theme chosen is remembered', async () => {
    await v.reload();
    await v.waitForSelector('html[data-ready]', { state: 'attached' });
    assert.equal(await V(() => document.documentElement.dataset.theme), 'dark');
    asked.length = 1;
    await v.click('#theme');
  });
  await ok('in the file, nothing can be changed', async () => {
    const was = (await state()).diagram;
    await v.keyboard.press('0');
    await v.waitForTimeout(1500);
    const [x, y] = await middle('stripe');
    await v.mouse.click(x, y);
    for (const k of ['Delete', 'Backspace', 'F2', 'b', 'Control+d', 'Control+z', 'Control+g', 'Shift+T'])
      await v.keyboard.press(k);
    await v.mouse.move(x, y);
    await v.mouse.down();
    await v.mouse.move(x - 90, y - 60, { steps: 4 });
    await v.mouse.up();
    assert.deepEqual((await state()).diagram, was);
    assert.deepEqual((await middle('stripe')).map(Math.round), [x - 90, y - 60].map(Math.round)); // it panned instead
  });
  await ok('keys pan, zoom and fit, and the zoom level follows', async () => {
    await v.click('#home');
    await v.waitForTimeout(1500);
    await V(() => document.activeElement.blur());
    const was = await rect('root');
    await v.keyboard.press('ArrowLeft');
    assert.equal(Math.round((await rect('root')).x - was.x), 70);
    await v.keyboard.press('+');
    await v.waitForTimeout(60);
    assert.equal(await v.innerText('#zoom'), '1.3×');
    await v.keyboard.press('-');
    await v.click('#zi');
    await v.waitForTimeout(60);
    assert.equal(await v.innerText('#zoom'), '1.6×');
    await v.keyboard.press('0');
    await v.waitForTimeout(1500);
    assert.equal(await v.innerText('#zoom'), '1.0×');
    await v.keyboard.press('/');
    assert.equal(await v.isVisible('#find'), true);
    await v.keyboard.type('zzzz');
    assert.equal(await v.innerText('#hits'), 'Nothing with that name.');
    await v.keyboard.press('Escape');
    assert.equal(await v.isVisible('#find'), false);
  });
  await ok('the tour flies in, and a press stops it', async () => {
    await v.click('#btour');
    await v.waitForTimeout(3500);
    assert.match(await crumbs(), /Orders service/);
    await v.mouse.click(5, 400);
    const at = await rect('root');
    await v.waitForTimeout(2000);
    assert.deepEqual(await rect('root'), at);
  });
  await ok('the file asked for nothing else and had no errors', async () => {
    assert.deepEqual(asked, [pathToFileURL(file).href]);
    assert.deepEqual(errs, []);
  });
  await ctx.close();
}

{
  const { ctx, v, V, rect, crumbs, errs } = await open(file, {
    viewport: { width: 420, height: 760 },
    hasTouch: true,
    reducedMotion: 'reduce',
    colorScheme: 'dark',
  });
  await ok('the theme follows the system', async () => {
    const corner = () => V(() => [...document.getElementById('c').getContext('2d').getImageData(2, 400, 1, 1).data]);
    assert.deepEqual((await corner()).slice(0, 3), [23, 21, 19]);
    await v.emulateMedia({ colorScheme: 'light' });
    await v.waitForTimeout(100);
    assert.deepEqual((await corner()).slice(0, 3), [231, 228, 223]);
  });
  await ok('two fingers zoom, and one drags', async () => {
    const cdp = await ctx.newCDPSession(v),
      touch = (type, ...at) =>
        cdp.send('Input.dispatchTouchEvent', { type, touchPoints: at.map(([x, y], id) => ({ x, y, id })) });
    const was = await rect('root');
    await touch('touchStart', [150, 400], [270, 400]);
    await touch('touchMove', [90, 400], [330, 400]);
    await touch('touchEnd');
    const wide = await rect('root');
    assert(wide.w > was.w * 1.7, `${was.w} ${wide.w}`);
    await touch('touchStart', [200, 400]);
    await touch('touchMove', [240, 430]);
    await touch('touchEnd');
    const moved = await rect('root');
    assert.deepEqual([moved.x - wide.x, moved.y - wide.y].map(Math.round), [40, 30]);
  });
  await ok('with reduced motion it is there at once; on a narrow screen the outline makes way', async () => {
    await v.click('#btree');
    await v.waitForTimeout(100);
    await v.locator('#rows .name', { hasText: 'Payments service' }).click();
    assert.equal(await v.isVisible('#tree'), false);
    await v.waitForTimeout(60);
    assert.match(await crumbs(), /Payments service/);
    assert.deepEqual(errs, []);
  });
  await ctx.close();
}

{
  const started = make(original, 'started', 'ordersdb');
  const { ctx, crumbs, errs } = await open(started);
  await ok('a file can be made to open on one box', async () => {
    assert.match(await crumbs(), /Orders database/);
    assert.deepEqual(errs, []);
  });
  await ctx.close();
}

console.log(`${n - bad} of ${n} passed`);
await browser.close();
rmSync(tmp, { recursive: true, force: true });
process.exit(bad ? 1 : 0);
