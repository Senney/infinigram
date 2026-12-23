// Runs the real desktop app off screen: edits, saves, reopens, crashes and recovers. No window opens. Usage: node test/desktop.mjs [screenshot]. Build first.
import assert from 'node:assert';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { _electron } from 'playwright';

// path.resolve drops the trailing slash. On Windows a trailing backslash would escape the quote after it.
const root = path.resolve(fileURLToPath(new URL('..', import.meta.url))),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'zoom-')),
  f = path.join(dir, 'shop.izd');
const executablePath = process.env.APP || createRequire(import.meta.url)('electron');
// Without this, Electron would put an error box on the screen.
assert(process.env.APP || fs.existsSync(path.join(root, 'dist-electron', 'main.cjs')), 'Run npm run build first');
const errs = [],
  logs = [];
let running;
async function launch(...extra) {
  const log = path.join(dir, `net${logs.length}.json`);
  logs.push(log);
  const app = await _electron.launch({
    executablePath,
    args: [
      '--no-sandbox',
      ...(process.env.APP ? [] : [root]),
      '--hidden',
      '--log-net-log=' + log,
      '--user-data-dir=' + path.join(dir, 'data'),
      ...extra,
    ],
  });
  running = app;
  const p = await app.firstWindow();
  p.setDefaultTimeout(30000);
  p.on('pageerror', (e) => errs.push(e.message));
  await p.waitForSelector('html[data-ready]', { state: 'attached' });
  await app.evaluate(({ dialog }, f) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath: globalThis.saveTo ?? f });
    dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [f] });
    dialog.showMessageBox = async () => ({ response: globalThis.answer ?? 2 });
  }, f);
  const title = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].getTitle());
  const name = (v) =>
    p.evaluate((v) => (v && __zoom.change([{ t: 'set', id: 'orders', v: { name: v } }]), __zoom.id('orders')?.name), v);
  return { app, p, title, name };
}
const onDisk = () => JSON.parse(fs.readFileSync(f, 'utf8')).root.kids.find((k) => k.id === 'orders').name;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const ok = (t) => console.log('ok   ' + t);
try {
  let { app, p, title, name } = await launch();
  const seen = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().some((w) => w.isVisible()));
  assert.equal(await seen(), false);
  assert(await p.isVisible('#start'));
  await p.click('#ssample');
  await name('Orders two');
  await p.keyboard.press('Control+s');
  await wait(400);
  assert.equal(onDisk(), 'Orders two');
  assert.match(await title(), /^shop\.izd/);
  ok('saves to disk');
  await name('Orders three');
  await wait(100);
  assert.match(await title(), /^• shop/);
  ok('title shows unsaved changes');
  await p.keyboard.press('Control+o');
  await p.click('#unsaved button[value=no]');
  await wait(400);
  assert.equal(await name(), 'Orders two');
  ok('asks about unsaved work, then opens from disk');
  await app.evaluate((_, f) => (globalThis.saveTo = f), path.join(dir, 'pic.svg'));
  await p.click('#bmenu');
  await p.click('#msvg');
  await wait(800);
  assert.match(fs.readFileSync(path.join(dir, 'pic.svg'), 'utf8'), /^<svg[\s\S]*font-face[\s\S]*Orders two/);
  ok('exports SVG with its fonts');
  await app.evaluate((_, f) => (globalThis.saveTo = f), path.join(dir, 'page.html'));
  await p.click('#bmenu');
  await p.click('#mhtml');
  await wait(800);
  assert.match(
    fs.readFileSync(path.join(dir, 'page.html'), 'utf8'),
    /^<!doctype html>[\s\S]*font-face[\s\S]*Orders two/,
  );
  ok('exports a web page');
  if (process.argv[2]) await p.screenshot({ path: process.argv[2] });

  await name('Never saved');
  await wait(1200);
  // The process Playwright started can be a shell around the app, so ask the app for its own id.
  process.kill(await app.evaluate(() => process.pid), 'SIGKILL');
  await wait(500);
  ({ app, p, title, name } = await launch());
  assert.equal(await name(), 'Never saved');
  assert.match(await title(), /^• shop\.izd/);
  await p.keyboard.press('Control+s');
  await wait(400);
  assert.equal(onDisk(), 'Never saved');
  ok('unsaved work survives a crash, and still belongs to its file');

  await name('Mine');
  fs.writeFileSync(f, fs.readFileSync(f, 'utf8').replace('Never saved', 'Theirs'));
  fs.utimesSync(f, new Date(), new Date(Date.now() + 5000));
  await p.keyboard.press('Control+s');
  await wait(400);
  assert.equal(onDisk(), 'Theirs');
  await app.evaluate(() => (globalThis.answer = 0));
  await p.keyboard.press('Control+s');
  await wait(400);
  assert.equal(onDisk(), 'Mine');
  ok('warns before replacing changes made by another program');

  await app.close();
  const g = path.join(dir, 'other file.izd');
  fs.writeFileSync(g, fs.readFileSync(f, 'utf8').replace('Mine', 'From the desktop'));
  ({ app, p, title, name } = await launch(g));
  await wait(900);
  assert.equal(await name(), 'From the desktop');
  assert.match(await title(), /^other file\.izd/);
  await p.keyboard.press('Control+n');
  await wait(200);
  assert.deepEqual(await p.locator('#recent button').evaluateAll((l) => l.map((b) => b.firstChild.textContent)), [
    'other file.izd',
    'shop.izd',
  ]);
  ok('double-clicking a file opens it, and recent files are listed');
  await p.locator('#recent button').nth(1).click();
  await wait(400);
  assert.equal(await name(), 'Mine');
  fs.writeFileSync(f, '{"nope":1}');
  await p.keyboard.press('Control+o');
  await wait(400);
  assert.equal(await name(), 'Mine');
  assert.match(await p.innerText('#toast'), /not a diagram file/);
  ok('a bad file is refused and work is kept');
  await app.close();
  assert.deepEqual(errs, []);
  ok('no errors on the page');
  const urls = logs.flatMap((l) => fs.readFileSync(l, 'utf8').match(/"url":"(https?|wss?):[^"]+"/g) ?? []);
  assert.deepEqual([...new Set(urls)], []);
  ok('nothing went online');
} catch (e) {
  console.error('FAIL', e.message);
  process.exitCode = 1;
  // It is hidden, so nobody else would close it.
  await running?.evaluate(({ app }) => app.exit(1)).catch(() => {});
} finally {
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); // Windows lets go of files slowly
}
process.exit();
