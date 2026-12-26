// A Rust release updating itself to a newer one, for real: installs the first, lets the app's own update code fetch the
// second from a pretend release page while the app is open, and checks that the new version is in place once the app is
// closed. Once as when the app is simply closed, and once as with "Restart now", which opens it again.
// Usage: node installer/test/update.mjs <release installer> <newer release installer> <update program>
// Both installers are release builds, Infinigram-Setup-X.exe or Infinigram-X.dmg, and the second has the higher version
// of the same kind. The update program is crates/desk/examples/update.rs, built for the system under test. On Windows
// this changes the current user's programs and registry, so it only runs where CI is set. On Linux it runs the Windows
// files under Wine in a prefix of its own (WINEPREFIX, else /tmp/wp4); start it with xvfb-run.
import assert from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { mcpClient, ok, reached, until, wait } from './lib.mjs';

const WINE = process.platform === 'linux';
const MAC = process.platform === 'darwin';
assert(WINE || process.env.CI, 'This installs and removes Infinigram for real: only on a computer meant for tests.');
const [OLD, NEW, UPDATE] = process.argv.slice(2).map((p) => path.resolve(p));
assert(OLD && NEW && UPDATE, 'Give the installer, the newer installer and the update program.');
const version = (file) => /^Infinigram-(?:Setup-)?(.+)\.(exe|dmg)$/.exec(path.basename(file))[1];
const from = version(OLD),
  to = version(NEW);
assert.equal(to.includes('-dev.'), from.includes('-dev.'), 'An install only takes versions of its own kind.');

// Short, as the path of the app's socket on a Mac may be 104 bytes long at most.
const tmp = fs.mkdtempSync(MAC ? '/tmp/u-' : path.join(os.tmpdir(), 'update-'));

// ---------- the system: a Mac, Windows, or Wine's Windows ----------
const prefix = process.env.WINEPREFIX || '/tmp/wp4';
const home = process.env.WINE_HOME || '/tmp/wh';
if (WINE) for (const d of [home, prefix]) fs.mkdirSync(d, { recursive: true });
/** A path of this computer, as the program under test names it. */
const native = (p) => (WINE ? 'Z:' + p.replaceAll('/', '\\') : p);
// Wine crashes with the usual environment, so it gets only what it needs.
const env = WINE
  ? {
      PATH: process.env.PATH,
      HOME: home,
      WINEPREFIX: prefix,
      WINEDEBUG: '-all',
      DISPLAY: process.env.DISPLAY ?? '',
      XAUTHORITY: process.env.XAUTHORITY ?? '',
    }
  : { ...process.env };
const children = new Set();
/** Starts a program under test, with `data` as its settings folder. */
function start(program, args, data, stderr = 'inherit') {
  const own = { ...env, ...(data ? { INFINIGRAM_USER_DATA_DIR: native(data) } : {}) };
  const options = { env: own, stdio: ['pipe', 'pipe', stderr] };
  const child = WINE ? spawn('wine', [program, ...args], options) : spawn(program, args, options);
  child.done = new Promise((r) => child.once('exit', (code) => r(code)));
  children.add(child);
  child.once('exit', () => children.delete(child));
  return child;
}
const sync = (command, args) =>
  execFileSync(WINE ? 'wine' : command, WINE ? [command, ...args] : args, {
    env,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', WINE ? 'ignore' : 'inherit'],
  });
const local = WINE
  ? path.join(prefix, 'drive_c', sync('cmd', ['/c', 'echo %LOCALAPPDATA%']).trim().slice(3).replaceAll('\\', '/'))
  : process.env.LOCALAPPDATA;

const bundle = path.join(tmp, 'apps', 'Infinigram.app');
/** Where it is installed: as this script reaches it, and as it names itself. */
const folder = MAC ? bundle : path.join(local, 'Programs', 'Infinigram');
const program = MAC
  ? path.join(bundle, 'Contents/MacOS/Infinigram')
  : WINE
    ? `${sync('cmd', ['/c', 'echo %LOCALAPPDATA%']).trim()}\\Programs\\Infinigram\\Infinigram.exe`
    : path.join(folder, 'Infinigram.exe');
const installedVersion = () => {
  try {
    return sync(program, ['--version']).trim();
  } catch {
    // Missing for the moment of the swap.
    return '';
  }
};

async function install(installer) {
  if (MAC) {
    const mount = path.join(tmp, 'dmg');
    sync('hdiutil', ['attach', installer, '-nobrowse', '-readonly', '-mountpoint', mount]);
    fs.rmSync(bundle, { recursive: true, force: true });
    sync('ditto', [path.join(mount, 'Infinigram.app'), bundle]);
    sync('hdiutil', ['detach', mount, '-force']);
  } else {
    const child = start(installer, ['/S'], undefined, 'ignore');
    assert.equal(await child.done, 0, 'The installer failed');
  }
  assert.equal(installedVersion(), from);
}
/** Ends whatever still runs from the installed program. */
function stopAll() {
  try {
    if (MAC) execFileSync('pkill', ['-9', '-f', bundle], { stdio: 'ignore' });
    else sync('taskkill', ['/F', '/IM', 'Infinigram.exe']);
  } catch {
    /* nothing was running */
  }
}
/** Whether a process of the Mac bundle runs. */
function runs() {
  try {
    execFileSync('pgrep', ['-f', bundle], { stdio: 'ignore' });
    return true;
  } catch {
    return false;
  }
}
/** An MCP server, as an AI app starts it, to reach the app behind it. */
const line = (data) => mcpClient(start(program, ['mcp'], data, 'ignore'));
async function end(child) {
  child.kill('SIGKILL');
  await child.done;
  // Its mutex and its files are let go of a moment later.
  await wait(700);
}

// ---------- the pretend release page ----------
const file = fs.readFileSync(NEW),
  sha = createHash('sha256').update(file).digest('hex');
let fetched = 0;
const server = http.createServer((q, r) => {
  const at = `http://127.0.0.1:${server.address().port}/`;
  const name = path.basename(NEW);
  if (!q.url.startsWith('/latest')) {
    fetched++;
    return r.end(file);
  }
  const asset = { name, size: file.length, digest: 'sha256:' + sha, browser_download_url: at + name };
  r.writeHead(200, { 'content-type': 'application/json' });
  r.end(JSON.stringify([{ tag_name: 'v' + to, prerelease: to.includes('-dev.'), assets: [asset] }]));
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

// ---------- the update, both ways ----------
async function update(restart) {
  const data = path.join(tmp, restart ? 'r' : 'c');
  fs.mkdirSync(data);
  await install(OLD);
  const app = start(program, ['--hidden'], data, 'ignore');
  const first = await line(data);
  await reached(first);
  await end(first);
  // Only the swap on a Mac reads the process id; under Wine it is not the one Windows knows.
  const feed = `http://127.0.0.1:${server.address().port}/latest`;
  // Its environment reaches the installer and so the app that is opened again.
  const updater = start(UPDATE, [feed, program, from, native(data), String(app.pid)], data);
  let said = '';
  updater.stdout.on('data', (part) => (said += part));
  await until('the newer version to be downloaded', () => said.includes('\n') || updater.exitCode !== null, 180);
  assert.equal(said.trim(), `ready ${to}`);
  assert.equal(installedVersion(), from, 'Nothing is to change before the app closes');
  updater.stdin.end(restart ? 'restart\n' : 'close\n');
  assert.equal(await updater.done, 0, 'The update program failed');
  await wait(1500);
  assert.equal(installedVersion(), from, 'Nothing is to change while the app is open');
  await end(app);

  await until(
    'the newer version to be in place',
    () => installedVersion() === to && (MAC || !fs.existsSync(path.join(folder, 'next'))),
    180,
  );
  // A moment for the installer to finish, or for the swapped bundle to be opened.
  await wait(5000);
  if (MAC) {
    sync('codesign', ['--verify', '--deep', '--strict', bundle]);
    assert.equal(runs(), restart, restart ? 'It was not opened again' : 'It was opened, unasked');
  } else {
    assert(fs.existsSync(path.join(folder, 'Uninstall.exe')));
    const after = await line(data);
    if (restart) await reached(after);
    else assert((await after.outline()).error, 'It was opened, unasked');
    await end(after);
  }
  stopAll();
  await wait(1500);
}

try {
  if (!MAC) {
    if (WINE) fs.rmSync(folder, { recursive: true, force: true });
    assert(!fs.existsSync(folder), 'Infinigram is installed here already.');
  }
  await update(false);
  ok(`updated itself from ${from} to ${to} when the app closed`);
  await update(true);
  ok('and with "Restart now", which opened it again');
  assert.equal(fetched, 2);
  if (!MAC) {
    const uninstall = start(`${program.slice(0, program.lastIndexOf('\\'))}\\Uninstall.exe`, ['/S'], undefined);
    await uninstall.done;
    await until('it to be removed', () => !fs.existsSync(folder));
    ok('and it can be removed');
  }
} catch (e) {
  console.error('FAIL', e.stack ?? e.message);
  process.exitCode = 1;
} finally {
  stopAll();
  for (const child of children) child.kill('SIGKILL');
  server.close();
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
