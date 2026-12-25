// Opens the built editor in a real browser, for the tests that drive it.
// CHROME picks another browser. The first argument, if any, is a folder for screenshots.
import assert from 'node:assert';
import { mkdirSync } from 'node:fs';
import { chromium } from 'playwright';
import { preview } from 'vite';

export const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });
const server = await preview({ preview: { port: 0, host: '127.0.0.1' }, logLevel: 'error' });
const url = `http://127.0.0.1:${server.httpServer.address().port}/`;
export const browser = await chromium.launch({
  executablePath: process.env.CHROME || undefined,
  // Text comes out the same whatever the font settings of the computer are.
  args: ['--no-sandbox', '--font-render-hinting=none'],
});
let n = 0,
  bad = 0;

/** Runs some tests on a page of their own. Without the sample, the start window is still open. */
export async function group(tests, { sample = true } = {}) {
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

/** Reports, cleans up and ends the process. */
export async function finish(cleanUp = () => {}) {
  console.log(`${n - bad} of ${n} passed`);
  await browser.close();
  await server.close();
  cleanUp();
  process.exit(bad ? 1 : 0);
}
