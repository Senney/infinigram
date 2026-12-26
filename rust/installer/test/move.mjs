// The move from the Electron version, for real: installs a released Electron build, gives it recent files and unsaved
// work, lets it update itself from a pretend release page to the Rust release (with "Restart now", as
// test/update.mjs does), and checks that the Rust app is there, runs and has kept both.
// Usage: node rust/installer/test/move.mjs <released installer> <Rust release installer> [folder for screenshots]
// Both are Infinigram-Setup-X.exe on Windows and Infinigram-X.dmg on a Mac, and the second has the higher version of the
// same kind. It uses the real settings folder, so it only runs where CI is set and Infinigram has never run.
import assert from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { mcpClient, ok, pictured, reached, until, wait } from './lib.mjs';

const win = process.platform === 'win32';
assert(process.env.CI && (win || process.platform === 'darwin'), 'Only on a Windows or Mac meant for tests.');
const [OLD, NEW, shots] = process.argv.slice(2).map((p) => path.resolve(p));
assert(OLD && NEW, 'Give the released installer and the new one.');
if (shots) fs.mkdirSync(shots, { recursive: true });
const root = path.resolve(fileURLToPath(new URL('../../..', import.meta.url)));
const { _electron } = createRequire(path.join(root, 'package.json'))('playwright');
const version = (file) => /^Infinigram-(?:Setup-)?(.+)\.(exe|dmg)$/.exec(path.basename(file))[1];
const from = version(OLD),
  to = version(NEW);
assert.equal(to.includes('-dev.'), from.includes('-dev.'), 'An install only takes versions of its own kind.');

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'move-'));
const data = win
  ? path.join(process.env.APPDATA, 'Infinigram')
  : path.join(os.homedir(), 'Library/Application Support/Infinigram');
const bundle = path.join(dir, 'apps', 'Infinigram.app');
const folder = win ? path.join(process.env.LOCALAPPDATA, 'Programs', 'Infinigram') : bundle;
const program = win ? path.join(folder, 'Infinigram.exe') : path.join(bundle, 'Contents/MacOS/Infinigram');
assert(!fs.existsSync(data) && !fs.existsSync(folder), 'Infinigram has been used here already.');

const run = (command, args) => execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const stopAll = () => {
  try {
    if (win) run('taskkill', ['/F', '/IM', 'Infinigram.exe']);
    else run('pkill', ['-9', '-f', bundle]);
  } catch {
    /* nothing was running */
  }
};
const read = (file) => {
  try {
    return fs.readFileSync(file, 'utf8');
  } catch {
    return '';
  }
};

// ---------- install the released version ----------
if (win) {
  execFileSync(OLD, ['/S'], { stdio: 'inherit' });
  fs.writeFileSync(path.join(folder, 'my notes.txt'), 'mine');
  assert(fs.existsSync(path.join(folder, 'resources', 'app.asar')), 'This is not the Electron version.');
} else {
  const mount = path.join(dir, 'dmg');
  run('hdiutil', ['attach', OLD, '-nobrowse', '-readonly', '-mountpoint', mount]);
  run('ditto', [path.join(mount, 'Infinigram.app'), bundle]);
  run('hdiutil', ['detach', mount, '-force']);
  assert(fs.existsSync(path.join(bundle, 'Contents/Resources/app.asar')), 'This is not the Electron version.');
}
ok(`installed the released ${from}`);

// ---------- the pretend release page ----------
const file = fs.readFileSync(NEW),
  sha = createHash('sha256').update(file).digest('hex');
const server = http.createServer((q, r) => {
  if (!q.url.startsWith('/latest')) return r.end(file);
  const at = `http://127.0.0.1:${server.address().port}/`;
  const name = path.basename(NEW);
  const asset = { name, size: file.length, digest: 'sha256:' + sha, browser_download_url: at + name };
  r.writeHead(200, { 'content-type': 'application/json' });
  r.end(JSON.stringify([{ tag_name: 'v' + to, prerelease: to.includes('-dev.'), assets: [asset] }]));
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

// ---------- use it ----------
const docs = path.join(dir, 'docs');
fs.mkdirSync(docs);
const sample = fs.readFileSync(path.join(root, 'src/sample.json'), 'utf8');
const earlier = path.join(docs, 'earlier.izd'),
  shop = path.join(docs, 'shop.izd');
fs.writeFileSync(earlier, sample);
fs.writeFileSync(shop, sample);

let app;
/** Starts the Electron app with its own settings folder, off screen. */
async function launch(...args) {
  app = await _electron.launch({ executablePath: program, args: ['--no-sandbox', '--hidden', ...args] });
  const page = await app.firstWindow();
  page.setDefaultTimeout(120000);
  await page.waitForSelector('html[data-ready]', { state: 'attached' });
  return page;
}
const recent = () => JSON.parse(read(path.join(data, 'session.json')) || '{}').recent ?? [];
const named = (name) => recent().some((f) => path.basename(f) === name);

try {
  let page = await launch(earlier);
  await until('the first file to be remembered', () => named('earlier.izd'));
  await app.close();

  page = await launch(`--update-feed=http://127.0.0.1:${server.address().port}/latest`, shop);
  await until('the second file to be remembered', () => named('shop.izd'));
  const DRAFT = 'Orders, not saved yet';
  await page.evaluate((name) => window.__zoom.change([{ t: 'set', id: 'orders', v: { name } }]), DRAFT);
  await until('the unsaved work to be kept', () => {
    const session = JSON.parse(read(path.join(data, 'session.json')) || '{}');
    return session.dirty && read(path.join(data, 'draft.json')).includes(DRAFT);
  });
  await page.waitForSelector('#update');
  assert.match(await page.innerText('#update'), /Update ready[\s\S]*Restart now/);
  ok('the released app downloaded and checked the Rust version');
  await page.evaluate(() => document.querySelector('#start').open && document.querySelector('#start').close());
  // It closes as it is clicked, so the click may not get to report back.
  await page.click('#ugo').catch(() => {});

  // ---------- the Rust version ----------
  await until(
    'the Rust version to be in place',
    () =>
      win
        ? fs.existsSync(path.join(folder, 'THIRD-PARTY-LICENSES.txt')) &&
          !fs.existsSync(path.join(folder, 'next')) &&
          fs.existsSync(path.join(folder, 'Uninstall.exe'))
        : fs.existsSync(path.join(bundle, 'Contents/Resources/THIRD-PARTY-LICENSES.txt')),
    180,
  );
  // A moment for the installer to finish, or for the swapped bundle to be opened.
  await wait(3000);
  assert.equal(run(program, ['--version']).trim(), to);
  if (win) {
    assert.deepEqual(fs.readdirSync(folder).sort(), [
      'Infinigram.exe',
      'LICENSES.txt',
      'THIRD-PARTY-LICENSES.txt',
      'Uninstall.exe',
      'my notes.txt',
    ]);
  } else {
    assert(!fs.existsSync(path.join(bundle, 'Contents/Resources/app.asar')));
    run('codesign', ['--verify', '--deep', '--strict', bundle]);
  }
  ok(`updated itself to ${to}, and nothing of Electron is left beside the program`);

  // "Restart now" opens it again. It is reached as an AI app reaches it.
  const child = spawn(program, ['mcp'], { stdio: ['pipe', 'pipe', 'inherit'] });
  const line = await mcpClient(child);
  assert.match(await reached(line), new RegExp(DRAFT));
  assert(named('shop.izd') && named('earlier.izd'), 'The recent files were lost: ' + recent());
  assert(read(path.join(data, 'draft.json')).includes(DRAFT));
  await until('the finished update to be cleared', () => !JSON.parse(read(path.join(data, 'updates.json'))).ready, 60);
  ok('it was opened again, with the recent files and the unsaved work');
  child.kill();
  stopAll();
  await wait(1500);

  const shot = path.join(shots ?? dir, 'after-the-move.png');
  const hidden = spawn(program, ['--hidden', `--shot=${shot}`], { stdio: ['ignore', 'ignore', 'inherit'] });
  await pictured(shot);
  hidden.kill('SIGKILL');
  await wait(1500);
  assert.equal(fs.readFileSync(shop, 'utf8'), sample, 'The file itself was not to be saved');

  if (win) {
    execFileSync(path.join(folder, 'Uninstall.exe'), ['/S']);
    await until('it to be removed', () => fs.readdirSync(folder).join() === 'my notes.txt');
    ok('and it can be removed');
  }
} catch (e) {
  console.error('FAIL', e.stack ?? e.message);
  console.error('updates.json:', read(path.join(data, 'updates.json')));
  console.error('session.json:', read(path.join(data, 'session.json')));
  console.error('crash.log:', read(path.join(data, 'crash.log')));
  process.exitCode = 1;
  await app?.evaluate(({ app }) => app.exit(1)).catch(() => {});
} finally {
  stopAll();
  server.close();
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
