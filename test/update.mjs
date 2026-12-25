// Runs the real app off screen against a pretend release page. From source, or on Linux, it checks what the app says.
// With APP and SETUP set to an installed app and its installer (.exe or .dmg), it also updates that app for real, twice.
// Only do that on a computer meant for tests: the second time ends with the app opening in a normal window.
// Usage: node test/update.mjs [screenshot]. Build first.
import assert from 'node:assert';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { _electron } from 'playwright';

const { APP, SETUP } = process.env,
  root = path.resolve(fileURLToPath(new URL('..', import.meta.url))),
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'update-')),
  win = process.platform === 'win32',
  real = !!(APP && SETUP),
  // The app only follows its own kind of version, and package.json has the version that it was built with.
  dev = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version.includes('-dev.'),
  named = (n, d = dev) => (d ? n + '-dev.1798192800000' : n);
const ok = (t) => console.log('ok   ' + t);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, f, seconds = 120) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await wait(250)) if (await f()) return;
  throw new Error('Waited too long for: ' + what);
}

// ---------- the pretend release page ----------
const file = real ? fs.readFileSync(SETUP) : Buffer.from('not used'),
  sha = createHash('sha256').update(file).digest('hex');
let version = named('99.0.0'),
  digest = sha,
  status = 200;
const server = http.createServer((q, r) => {
  const url = new URL(q.url, 'http://localhost');
  if (url.pathname === '/latest') {
    const at = `http://127.0.0.1:${server.address().port}/`,
      asset = (name) => ({ name, size: file.length, digest: 'sha256:' + digest, browser_download_url: at + name });
    r.writeHead(status, { 'content-type': 'application/json' });
    const release = (v) => ({
      tag_name: 'v' + v,
      prerelease: v.includes('-dev.'),
      assets: [asset(`Infinigram-Setup-${v}.exe`), asset(`Infinigram-${v}.dmg`)],
    });
    // The first page only has higher versions of the other kind, which must not be offered.
    if (url.searchParams.get('page') === '1')
      return r.end(JSON.stringify(Array.from({ length: 100 }, (_, i) => release(named(`100.0.${i}`, !dev)))));
    const list = [release(version)];
    // The newest one is only out for the other system so far.
    if (real)
      list.unshift({
        tag_name: 'v' + named('99.0.1'),
        assets: [asset(win ? `Infinigram-${named('99.0.1')}.dmg` : `Infinigram-Setup-${named('99.0.1')}.exe`)],
      });
    r.end(JSON.stringify(list));
  } else r.end(file);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

let runs = 0,
  app;
async function launch(data = `data${runs++}`) {
  app = await _electron.launch({
    executablePath: APP || createRequire(import.meta.url)('electron'),
    args: [
      '--no-sandbox',
      ...(APP ? [] : [root]),
      '--hidden',
      `--update-feed=http://127.0.0.1:${server.address().port}/latest`,
      '--user-data-dir=' + path.join(dir, data),
    ],
  });
  const p = await app.firstWindow();
  p.setDefaultTimeout(120000);
  await p.waitForSelector('html[data-ready]', { state: 'attached' });
  return p;
}
const phase = (p) => p.evaluate(async () => (await window.desktop.update()).phase);

try {
  version = named('0.0.1');
  let p = await launch();
  await until('the check', async () => (await phase(p)) === 'newest');
  assert.equal(await p.isVisible('#update'), false);
  ok('says nothing when there is nothing newer');
  await p.evaluate(() => document.querySelector('#start').close());
  await p.click('#bmenu');
  await p.click('#mupdate');
  await p.waitForFunction(() => /newest version/.test(document.querySelector('#toast').textContent));
  status = 500;
  await p.click('#bmenu');
  await p.click('#mupdate');
  await p.waitForFunction(() => /could not be reached/.test(document.querySelector('#toast').textContent));
  assert.equal(await p.isVisible('#update'), false);
  status = 200;
  ok('answers when asked from the menu, also without a connection');
  await p.click('#bmenu');
  await p.uncheck('#mauto');
  await wait(300);
  await app.close();
  version = named('99.0.0');
  p = await launch('data0');
  await wait(1500);
  assert.equal(await phase(p), 'idle');
  assert.equal(await p.isChecked('#mauto'), false);
  ok('looks for nothing when automatic updates are off');
  await app.close();

  if (!real) {
    p = await launch();
    await p.waitForSelector('#update');
    const text = await p.innerText('#update');
    assert(text.includes(`Version ${version} is out`) && text.includes('Download'), text);
    ok('a copy that cannot update itself points to the download');
    await p.evaluate(() => document.querySelector('#start').close());
    await app.evaluate(
      ({ BrowserWindow }, version) =>
        BrowserWindow.getAllWindows()[0].webContents.send('update', {
          phase: 'ready',
          version,
          current: '0.4.0',
          auto: true,
        }),
      version,
    );
    await p.waitForFunction(() => /Update ready/.test(document.querySelector('#update').textContent));
    if (process.argv[2]) await p.screenshot({ path: process.argv[2] });
    await p.click('#uclose');
    assert.equal(await p.isVisible('#update'), false);
    ok('the notice can be dismissed');
    await app.close();
  } else {
    digest = '0'.repeat(64);
    p = await launch();
    await until('the refusal', async () => (await phase(p)) === 'failed');
    assert.equal(await p.isVisible('#update'), false);
    ok('refuses a damaged download');
    await app.close();
    digest = sha;

    // This file goes missing, and only a new copy of the app brings it back.
    const mark = win
      ? path.join(path.dirname(APP), 'resources', 'LICENSES.txt')
      : path.resolve(APP, '../../Resources/LICENSES.txt');
    const ids = () => {
      try {
        return win
          ? execFileSync('tasklist', ['/FI', `IMAGENAME eq ${path.basename(APP)}`, '/NH'], { encoding: 'utf8' }).match(
              /\.exe\s+\d+/g,
            )
          : execFileSync('pgrep', ['-f', APP], { encoding: 'utf8' }).match(/\d+/g);
      } catch {
        return null;
      }
    };
    p = await launch();
    await p.waitForSelector('#update');
    assert.match(await p.innerText('#update'), /Update ready[\s\S]*Restart now/);
    assert.equal((await p.evaluate(() => window.desktop.update())).version, version);
    ok(
      'downloads in the background, past versions of the other kind and one that has no file for this system, and shows the notice',
    );
    fs.rmSync(mark);
    await app.close();
    await until('the new version', () => fs.existsSync(mark));
    await wait(5000);
    assert.equal(ids(), null);
    ok('installs when the app closes, and stays closed');

    p = await launch();
    await p.waitForSelector('#update');
    fs.rmSync(mark);
    await p.evaluate(() => window.desktop.dirty(false));
    await p.evaluate(() => document.querySelector('#start').close());
    await p.click('#ugo');
    await until('the new version', () => fs.existsSync(mark));
    await until('the app to open again', () => ids());
    await wait(3000);
    assert(ids(), 'The app opened, but did not stay open');
    if (win) execFileSync('taskkill', ['/F', '/T', '/IM', path.basename(APP)]);
    else execFileSync('pkill', ['-f', APP]);
    ok('"Restart now" installs and opens the app again');
  }
} catch (e) {
  console.error('FAIL', e.message);
  process.exitCode = 1;
  await app?.evaluate(({ app }) => app.exit(1)).catch(() => {});
} finally {
  server.close();
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
