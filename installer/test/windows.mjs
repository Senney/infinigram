// Installs, upgrades and removes the Windows build for real, and checks what is left each time: files, registry,
// shortcut, the running app, and the MCP server that keeps the program in use.
// Usage: node installer/test/windows.mjs <setup.exe> [folder for screenshots]
// On Windows this changes the current user's programs and registry, so it only runs where CI is set. Elsewhere it runs
// under Wine in a prefix of its own (WINEPREFIX, else /tmp/wp3); start it with xvfb-run.
import assert from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { flavour } from '../flavour.mjs';
import { mcpClient, ok, pictured, reached, until, wait } from './lib.mjs';

const WINE = process.platform !== 'win32';
assert(WINE || process.env.CI, 'This installs and removes Infinigram for real: only on a computer meant for tests.');
const [setup, shots] = process.argv.slice(2).map((p) => path.resolve(p));
assert(setup, 'Give the installer.');
if (shots) fs.mkdirSync(shots, { recursive: true });

const prefix = process.env.WINEPREFIX || '/tmp/wp3';
const home = process.env.WINE_HOME || '/tmp/wh';
if (WINE) for (const d of [home, prefix]) fs.mkdirSync(d, { recursive: true });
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
  : process.env;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'install-'));

// ---------- Windows, real or Wine's ----------
/** A path of this computer, as a Windows program names it. */
const win = (p) => (WINE ? 'Z:' + p.replaceAll('/', '\\') : p);
/** A path that Windows gave, on the C drive, as this script reaches it. */
const local = (p) => (WINE ? path.join(prefix, 'drive_c', p.slice(3).replaceAll('\\', '/')) : p);
const running = new Set();
function start(program, args, options = {}) {
  const child = WINE ? spawn('wine', [program, ...args], { env, ...options }) : spawn(program, args, options);
  child.done = new Promise((r) => child.once('exit', (code) => r(code)));
  running.add(child);
  child.once('exit', () => running.delete(child));
  return child;
}
/** Runs a command line exactly as written, as the updater writes it, and returns its exit code. */
async function line(command, seconds = 120) {
  const bat = path.join(tmp, 'run.bat');
  fs.writeFileSync(bat, `@echo off\r\n${command.replaceAll('%', '%%')}\r\nexit /b %errorlevel%\r\n`);
  const child = start(WINE ? 'cmd' : process.env.ComSpec, ['/c', win(bat)], { stdio: 'ignore' });
  const code = await Promise.race([child.done, wait(seconds * 1000).then(() => 'timeout')]);
  assert.notEqual(code, 'timeout', 'Did not end: ' + command);
  return code;
}
const install = (setup, args = '/S', seconds) => line(`"${win(setup)}" ${args}`, seconds);
const sync = (command, args) =>
  execFileSync(WINE ? 'wine' : command, WINE ? [command, ...args] : args, {
    env,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  });
/** A value in the registry, the key's own with no name. Null when there is none. */
function reg(key, name) {
  let out;
  try {
    out = sync('reg', ['query', key, ...(name === undefined ? ['/ve'] : ['/v', name])]);
  } catch {
    return null;
  }
  const found = out.split(/\r?\n/).find((l) => /\sREG_\w+(\s|$)/.test(l));
  const value = found?.split(/\sREG_\w+\s*/)[1]?.trim() ?? null;
  return value === '(value not set)' ? null : value;
}
const hasKey = (key) => {
  try {
    sync('reg', ['query', key]);
    return true;
  } catch {
    return false;
  }
};
const regAdd = (key, name, value) =>
  sync('reg', ['add', key, ...(name === undefined ? ['/ve'] : ['/v', name]), '/d', value, '/f']);
const regDelete = (key) => {
  try {
    sync('reg', ['delete', key, '/f']);
  } catch {
    /* it was not there */
  }
};

const [LOCALAPPDATA, APPDATA] = sync(WINE ? 'cmd' : process.env.ComSpec, ['/c', 'echo %LOCALAPPDATA%;%APPDATA%'])
  .trim()
  .split(';');
const programs = `${LOCALAPPDATA}\\Programs`;
const menu = `${APPDATA}\\Microsoft\\Windows\\Start Menu\\Programs`;
const CLASSES = 'HKCU\\Software\\Classes';

/** Where the installer's flavour goes, and what its names are. */
function place(release, version) {
  const kind = flavour(release),
    dir = `${programs}\\${kind.name}`;
  return {
    ...kind,
    version,
    dir,
    exe: `${dir}\\${kind.name}.exe`,
    lnk: `${menu}\\${kind.name}.lnk`,
    unkey: `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${kind.name}`,
    data: `${APPDATA}\\${kind.name}`,
  };
}
const versionOf = (setup) => /-Setup-(.+)\.exe$/.exec(path.basename(setup))[1];
const p = place(!path.basename(setup).startsWith(flavour(false).setup), versionOf(setup));

const there = (p) => fs.existsSync(local(p));
/** Every file under a folder, sorted, with "/" between folders. */
function files(dir) {
  if (!there(dir)) return null;
  return fs
    .readdirSync(local(dir), { recursive: true, withFileTypes: true })
    .filter((e) => !e.isDirectory())
    .map((e) => path.relative(local(dir), path.join(e.parentPath, e.name)).replaceAll('\\', '/'))
    .sort();
}
const installed = () => [`${p.name}.exe`, 'LICENSES.txt', 'THIRD-PARTY-LICENSES.txt', 'Uninstall.exe'].sort();
const asides = () => files(p.dir)?.filter((f) => f.includes('.old-')) ?? [];

function checkInstalled() {
  assert.deepEqual(
    files(p.dir).filter((f) => !f.includes('.old-') && !/mine|notes/.test(f)),
    installed(),
  );
  assert.equal(reg(p.unkey, 'DisplayName'), p.name);
  assert.equal(reg(p.unkey, 'DisplayVersion'), p.version);
  assert.equal(reg(p.unkey, 'UninstallString'), `"${p.dir}\\Uninstall.exe"`);
  assert.equal(reg(p.unkey, 'DisplayIcon'), p.exe);
  assert.equal(reg(`${CLASSES}\\${p.progid}\\shell\\open\\command`), `"${p.exe}" "%1"`);
  assert(there(p.lnk), 'No Start menu shortcut');
  assert.equal(sync(p.exe, ['--version']).trim(), p.version);
}
function checkRemoved(left = []) {
  assert.deepEqual(files(p.dir) ?? [], left);
  if (!left.length) assert(!there(p.dir), 'The folder is still there');
  assert(!hasKey(p.unkey), 'The uninstall key is still there');
  assert(!hasKey(`${CLASSES}\\${p.progid}`), 'The file type is still there');
  assert(!there(p.lnk), 'The shortcut is still there');
}

// ---------- the app and its MCP server ----------
let shot = 0;
/** Starts the installed app without ever showing its window. */
function app() {
  const to = path.join(shots ?? tmp, `windows-${shot++}.png`);
  fs.rmSync(to, { force: true });
  const child = start(p.exe, ['--hidden', `--shot=${win(to)}`], { stdio: ['ignore', 'ignore', 'inherit'] });
  child.shot = to;
  return child;
}
async function end(child) {
  child.kill('SIGKILL');
  await child.done;
  // Its mutex and its files are let go of a moment later.
  await wait(700);
}
/** An MCP server, as an AI app starts it. */
const mcp = () => mcpClient(start(p.exe, ['mcp'], { stdio: ['pipe', 'pipe', 'ignore'] }));

/** Uninstalls and waits: the uninstaller carries on from a copy of itself, so its end says nothing. */
async function remove(gone) {
  assert.equal(await line(`"${p.dir}\\Uninstall.exe" /S`), 0);
  await until(`${p.name} to be removed`, gone);
  await wait(500);
}
const put = (p, text = 'x') => {
  fs.mkdirSync(path.dirname(local(p)), { recursive: true });
  fs.writeFileSync(local(p), text);
};
const read = (p) => fs.readFileSync(local(p), 'utf8');

async function cleanSlate() {
  if (!WINE) {
    assert(!there(p.dir), `${p.name} is installed here already.`);
    return;
  }
  for (const d of [p.dir, p.data, p.lnk]) fs.rmSync(local(d), { recursive: true, force: true });
  regDelete(p.unkey);
  regDelete(`${CLASSES}\\${p.progid}`);
  regDelete(`${CLASSES}\\.izd`);
}

async function test() {
  assert.equal(await install(setup), 0);
  checkInstalled();
  // The release opens .izd files. A preview only offers itself under "Open with".
  if (p.release) assert.equal(reg(`${CLASSES}\\.izd`), p.progid);
  else assert.notEqual(reg(`${CLASSES}\\.izd\\OpenWithProgids`, p.progid), null);
  ok('installs');

  let a = app();
  let server = await mcp();
  assert.match(await reached(server), /#/);
  await pictured(a.shot);
  server.kill('SIGKILL');
  await server.done;
  ok('the installed app starts, draws itself, and answers over MCP');

  const before = fs.statSync(local(p.exe)).mtimeMs;
  const whole = () => {
    assert.equal(fs.statSync(local(p.exe)).mtimeMs, before);
    assert.deepEqual(files(p.dir), installed());
  };
  assert.equal(await install(setup), 2);
  whole();
  ok('a setup run while the app is open gives up and changes nothing');
  let from = Date.now();
  assert.equal(await install(setup, '/S /UPDATE'), 3);
  assert(Date.now() - from >= 30000, 'It did not wait 30 seconds');
  whole();
  ok('an update waits 30 seconds for the app, then gives up with 3');

  const later = install(setup, '/S /UPDATE');
  await wait(6000);
  await end(a);
  assert.equal(await later, 0);
  checkInstalled();
  ok('an update carries on once the app is closed');

  server = await mcp();
  assert.equal((await server.outline()).error, true);
  assert.equal(await install(setup, '/S /UPDATE'), 0);
  checkInstalled();
  assert.deepEqual(asides(), [`${p.name}.exe.old-0`]);
  assert(server.alive() && (await server.outline()).error);
  ok('installs over a running MCP server, which stays running');

  a = app();
  await reached(server);
  assert.deepEqual(asides(), [`${p.name}.exe.old-0`]);
  ok('the old MCP server still works with the new app');
  await end(a);
  await end(server);
  a = app();
  await until('the old version to be cleared', () => !asides().length, 30);
  await end(a);
  ok('the next start deletes the old version');

  assert.equal(await install(setup, '/S /UPDATE /RELAUNCH'), 0);
  server = await mcp();
  await reached(server);
  // The server first, so that the app is the only one of that name left to end.
  await end(server);
  sync('taskkill', ['/F', '/IM', `${p.name}.exe`]);
  await wait(1000);
  ok('/RELAUNCH opens the app again');

  const first = await mcp();
  assert.equal(await install(setup, '/S'), 0);
  const second = await mcp();
  assert.equal(asides().length, 1);
  a = app();
  await reached(second);
  // With _?= the uninstaller runs where it is, so its exit code can be read.
  assert.equal(await line(`"${p.dir}\\Uninstall.exe" /S _?=${p.dir}`), 2);
  assert.equal(files(p.dir).length, installed().length + 1);
  assert(hasKey(p.unkey) && first.alive() && second.alive());
  ok('uninstalling while the app is open is refused');
  await end(a);
  const mine = ['my notes.txt', 'folder/mine.txt'];
  for (const f of mine) put(`${p.dir}\\${f.replaceAll('/', '\\')}`, f);
  await remove(() => !hasKey(p.unkey));
  await until('the MCP servers to end', () => !first.alive() && !second.alive(), 15);
  checkRemoved([...mine].sort());
  for (const f of mine) assert.equal(read(`${p.dir}\\${f.replaceAll('/', '\\')}`), f);
  assert(!hasKey(`${CLASSES}\\.izd`), 'The .izd key is left');
  ok("uninstalls while MCP servers run, ends them, and leaves only the settings and a person's own files");
  fs.rmSync(local(p.dir), { recursive: true });
}

try {
  if (WINE) sync('cmd', ['/c', 'ver']);
  await cleanSlate();
  await test();
} catch (e) {
  console.error('FAIL', e.stack ?? e.message);
  if (there(`${p.data}\\crash.log`)) console.error(read(`${p.data}\\crash.log`));
  process.exitCode = 1;
} finally {
  for (const child of running) child.kill('SIGKILL');
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
