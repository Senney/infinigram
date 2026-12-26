// Installs, upgrades and removes the Windows builds for real, and checks what is left each time: files, registry,
// shortcut, the running app, and the MCP server that keeps the program in use.
// Usage: node rust/installer/test/windows.mjs <preview setup.exe> <release setup.exe> [folder for screenshots]
// On Windows this changes the current user's programs and registry, so it only runs where CI is set. Elsewhere it runs
// under Wine in a prefix of its own (WINEPREFIX, else /tmp/wp3); start it with xvfb-run.
import assert from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { flavour } from '../flavour.mjs';
import { mcpClient, ok, pictured, reached, until, wait } from './lib.mjs';

const WINE = process.platform !== 'win32';
assert(WINE || process.env.CI, 'This installs and removes Infinigram for real: only on a computer meant for tests.');
const [previewSetup, releaseSetup, shots] = process.argv.slice(2).map((p) => path.resolve(p));
assert(previewSetup && releaseSetup, 'Give the preview and the release installer.');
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

/** Where one flavour is installed, and what its names are. */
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
const preview = place(false, versionOf(previewSetup)),
  release = place(true, versionOf(releaseSetup));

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
const installed = (p) => [`${p.name}.exe`, 'LICENSES.txt', 'THIRD-PARTY-LICENSES.txt', 'Uninstall.exe'].sort();
const asides = (p) => files(p.dir)?.filter((f) => f.includes('.old-')) ?? [];

function checkInstalled(p) {
  assert.deepEqual(
    files(p.dir).filter((f) => !f.includes('.old-') && !/mine|notes/.test(f)),
    installed(p),
  );
  assert.equal(reg(p.unkey, 'DisplayName'), p.name);
  assert.equal(reg(p.unkey, 'DisplayVersion'), p.version);
  assert.equal(reg(p.unkey, 'UninstallString'), `"${p.dir}\\Uninstall.exe"`);
  assert.equal(reg(p.unkey, 'DisplayIcon'), p.exe);
  assert.equal(reg(`${CLASSES}\\${p.progid}\\shell\\open\\command`), `"${p.exe}" "%1"`);
  assert(there(p.lnk), 'No Start menu shortcut');
  assert.equal(sync(p.exe, ['--version']).trim(), p.version);
}
function checkRemoved(p, left = []) {
  assert.deepEqual(files(p.dir) ?? [], left);
  if (!left.length) assert(!there(p.dir), 'The folder is still there');
  assert(!hasKey(p.unkey), 'The uninstall key is still there');
  assert(!hasKey(`${CLASSES}\\${p.progid}`), 'The file type is still there');
  assert(!there(p.lnk), 'The shortcut is still there');
}

// ---------- the app and its MCP server ----------
let shot = 0;
/** Starts the installed app without ever showing its window. */
function app(p) {
  const to = path.join(shots ?? tmp, `${p.release ? 'release' : 'preview'}-${shot++}.png`);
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
const mcp = (p) => mcpClient(start(p.exe, ['mcp'], { stdio: ['pipe', 'pipe', 'ignore'] }));

/** Removes a flavour and waits: the uninstaller carries on from a copy of itself, so its end says nothing. */
async function remove(p, gone = () => !there(p.dir) && !hasKey(p.unkey)) {
  assert.equal(await line(`"${p.dir}\\Uninstall.exe" /S`), 0);
  await until(`${p.name} to be removed`, gone);
  await wait(500);
}
/** The names in electron-files.nsh, which the release installer has to clear away. */
const electron = fs
  .readFileSync(fileURLToPath(new URL('../electron-files.nsh', import.meta.url)), 'utf8')
  .split('\n')
  .map((l) => /Delete "\$INSTDIR\\(.+)"/.exec(l)?.[1].replaceAll('\\', '/'))
  .filter(Boolean);
const put = (p, text = 'x') => {
  fs.mkdirSync(path.dirname(local(p)), { recursive: true });
  fs.writeFileSync(local(p), text);
};
const read = (p) => fs.readFileSync(local(p), 'utf8');

async function cleanSlate() {
  if (!WINE) {
    assert(!there(preview.dir) && !there(release.dir), 'Infinigram is installed here already.');
    return;
  }
  for (const p of [preview, release]) {
    for (const d of [p.dir, p.data, p.lnk]) fs.rmSync(local(d), { recursive: true, force: true });
    regDelete(p.unkey);
    regDelete(`${CLASSES}\\${p.progid}`);
  }
  regDelete(`${CLASSES}\\.izd`);
}

/** The installed Electron version, as far as the preview could disturb it. */
function sentinel() {
  put(release.exe, 'the released app');
  put(release.lnk, 'its shortcut');
  regAdd(`${CLASSES}\\.izd`, undefined, release.progid);
  regAdd(release.unkey, 'DisplayVersion', '0.4.4');
  return () => {
    assert.deepEqual(files(release.dir), ['Infinigram.exe']);
    assert.equal(read(release.exe), 'the released app');
    assert.equal(read(release.lnk), 'its shortcut');
    assert.equal(reg(`${CLASSES}\\.izd`), release.progid);
    assert.equal(reg(release.unkey, 'DisplayVersion'), '0.4.4');
  };
}

async function testPreview() {
  const untouched = sentinel();
  assert.equal(await install(previewSetup), 0);
  checkInstalled(preview);
  assert(hasKey(`${CLASSES}\\.izd\\OpenWithProgids`));
  assert.notEqual(reg(`${CLASSES}\\.izd\\OpenWithProgids`, preview.progid), null);
  untouched();
  ok('preview: installs beside Infinigram, and only offers itself under "Open with"');

  let a = app(preview);
  let server = await mcp(preview);
  assert.match(await reached(server), /#/);
  await pictured(a.shot);
  server.kill('SIGKILL');
  await server.done;
  ok('preview: the installed app starts, draws itself, and answers over MCP');

  const before = fs.statSync(local(preview.exe)).mtimeMs;
  const whole = () => {
    assert.equal(fs.statSync(local(preview.exe)).mtimeMs, before);
    assert.deepEqual(files(preview.dir), installed(preview));
  };
  assert.equal(await install(previewSetup), 2);
  whole();
  ok('preview: a setup run while the app is open gives up and changes nothing');
  let from = Date.now();
  assert.equal(await install(previewSetup, '/S /UPDATE'), 3);
  assert(Date.now() - from >= 30000, 'It did not wait 30 seconds');
  whole();
  ok('preview: an update waits 30 seconds for the app, then gives up with 3');

  const later = install(previewSetup, '/S /UPDATE');
  await wait(6000);
  await end(a);
  assert.equal(await later, 0);
  checkInstalled(preview);
  ok('preview: an update carries on once the app is closed');

  server = await mcp(preview);
  assert.equal((await server.outline()).error, true);
  assert.equal(await install(previewSetup, '/S /UPDATE'), 0);
  checkInstalled(preview);
  assert.deepEqual(asides(preview), [`${preview.name}.exe.old-0`]);
  assert(server.alive() && (await server.outline()).error);
  ok('preview: installs over a running MCP server, which stays running');

  a = app(preview);
  await reached(server);
  assert.deepEqual(asides(preview), [`${preview.name}.exe.old-0`]);
  ok('preview: the old MCP server still works with the new app');
  await end(a);
  await end(server);
  a = app(preview);
  await until('the old version to be cleared', () => !asides(preview).length, 30);
  await end(a);
  ok('preview: the next start deletes the old version');

  assert.equal(await install(previewSetup, '/S /UPDATE /RELAUNCH'), 0);
  server = await mcp(preview);
  await reached(server);
  // The server first, so that the app is the only one of that name left to end.
  await end(server);
  sync('taskkill', ['/F', '/IM', `${preview.name}.exe`]);
  await wait(1000);
  ok('preview: /RELAUNCH opens the app again');

  const first = await mcp(preview);
  assert.equal(await install(previewSetup, '/S'), 0);
  const second = await mcp(preview);
  assert.equal(asides(preview).length, 1);
  a = app(preview);
  await reached(second);
  // With _?= the uninstaller runs where it is, so its exit code can be read.
  assert.equal(await line(`"${preview.dir}\\Uninstall.exe" /S _?=${preview.dir}`), 2);
  assert.equal(files(preview.dir).length, installed(preview).length + 1);
  assert(hasKey(preview.unkey) && first.alive() && second.alive());
  ok('preview: uninstalling while the app is open is refused');
  await end(a);
  await remove(preview);
  await until('the MCP servers to end', () => !first.alive() && !second.alive(), 15);
  checkRemoved(preview);
  assert.equal(reg(`${CLASSES}\\.izd\\OpenWithProgids`, preview.progid), null);
  untouched();
  ok('preview: uninstalls while MCP servers run, ends them, and leaves nothing but the settings');

  fs.rmSync(local(release.dir), { recursive: true });
  fs.rmSync(local(release.lnk));
  regDelete(release.unkey);
  regDelete(`${CLASSES}\\.izd`);
}

async function testRelease() {
  // A folder as today's Electron version leaves it, with things of a person's own in it. The program in it is a real
  // one, so that it is in use while it runs.
  const mine = ['my notes.txt', 'locales/mine.pak'];
  assert.equal(await install(previewSetup), 0);
  fs.mkdirSync(local(release.dir), { recursive: true });
  fs.copyFileSync(local(preview.exe), local(release.exe));
  for (const f of [...electron, 'Uninstall.exe', ...mine]) put(`${release.dir}\\${f.replaceAll('/', '\\')}`, f);
  regAdd(`${CLASSES}\\.izd`, undefined, release.progid);
  regAdd(release.unkey, 'DisplayVersion', '0.4.4');
  const old = files(release.dir);
  const to = `/D=${release.dir}`;

  const open = await mcp(release);
  let from = Date.now();
  assert.equal(await install(releaseSetup, `/S /UPDATE ${to}`), 3);
  assert(Date.now() - from >= 30000, 'It did not wait 30 seconds');
  assert.deepEqual(files(release.dir), old);
  assert.equal(reg(release.unkey, 'DisplayVersion'), '0.4.4');
  ok('release: leaves the Electron version whole while it is open');
  await end(open);

  assert.equal(await install(releaseSetup, `/S /UPDATE ${to}`), 0);
  checkInstalled(release);
  assert.deepEqual(files(release.dir), [...installed(release), ...mine].sort());
  assert(!there(`${release.dir}\\resources`));
  for (const f of mine) assert.equal(read(`${release.dir}\\${f.replaceAll('/', '\\')}`), f);
  assert.equal(reg(`${CLASSES}\\.izd`), release.progid);
  ok("release: replaces the Electron version, takes its files away, and keeps a person's own");

  let a = app(release);
  let server = await mcp(release);
  await reached(server);
  await pictured(a.shot);
  from = Date.now();
  assert.equal(await install(releaseSetup, '/S /UPDATE'), 3);
  ok('release: an update waits for the open app');
  await end(a);
  assert.equal(await install(releaseSetup, '/S /UPDATE'), 0);
  checkInstalled(release);
  assert(server.alive() && asides(release).length === 1);
  ok('release: installs over a running MCP server');

  // Each flavour ends only its own.
  const other = await mcp(preview);
  await remove(release, () => !hasKey(release.unkey));
  await until('the MCP server to end', () => !server.alive(), 15);
  checkRemoved(release, [...mine].sort());
  assert.equal(reg(`${CLASSES}\\.izd`), null);
  assert(other.alive(), "The preview's server was ended too");
  checkInstalled(preview);
  ok("release: uninstalls while MCP runs; only a person's own files and the preview remain");
  await end(other);
  await remove(preview);
  checkRemoved(preview);
  assert(!hasKey(`${CLASSES}\\.izd`), 'The .izd key is left empty');
  ok('both removed');
  fs.rmSync(local(release.dir), { recursive: true });
}

try {
  if (WINE) sync('cmd', ['/c', 'ver']);
  await cleanSlate();
  await testPreview();
  await testRelease();
} catch (e) {
  console.error('FAIL', e.stack ?? e.message);
  for (const p of [preview, release]) if (there(`${p.data}\\crash.log`)) console.error(read(`${p.data}\\crash.log`));
  process.exitCode = 1;
} finally {
  for (const child of running) child.kill('SIGKILL');
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
