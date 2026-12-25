// Updates: looks for a newer release on GitHub, of the same kind (stable or dev) as this one, downloads it in the
// background and installs it when the app closes.
// Nothing about the person or their diagrams is sent.
import { app, net, powerMonitor } from 'electron';
import { execFile, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { constants, createReadStream, existsSync, readFileSync, writeFileSync } from 'node:fs';
import fs from 'node:fs/promises';
import path from 'node:path';
import { promisify } from 'node:util';
import type { Update } from '../src/desktop';
import { FEED, newer, newest, PER_PAGE, REPO, type Release } from './release';

const run = promisify(execFile);
const FIRST = 10_000, // after launch, so that it does not slow the start down
  EVERY = 4 * 3600_000,
  STALLED = 60_000,
  TRIES = 3,
  PAGES = 10;

/** An update that is downloaded and checked: the installer on Windows, the new app itself on a Mac. */
interface Ready {
  version: string;
  path: string;
  sha256: string;
  /** How often installing it was started. */
  tries: number;
}
let saved: { auto: boolean; ready: Ready | null } = { auto: true, ready: null };
let phase: Update['phase'] = 'idle';
let found: Release | null = null;
let busy: Promise<void> | null = null;
let restarting = false,
  shuttingDown = false;
let tell: (u: Update) => void = () => {};

/** Tests bring their own releases. Only together with --hidden, so that nothing else can point the app elsewhere. */
const testFeed = app.commandLine.hasSwitch('hidden') ? app.commandLine.getSwitchValue('update-feed') : '';
const automatic = () => saved.auto && (!!testFeed || (app.isPackaged && !app.commandLine.hasSwitch('hidden')));
const folder = () => path.join(app.getPath('userData'), 'updates');
const settings = () => path.join(app.getPath('userData'), 'updates.json');
const keep = () => fs.writeFile(settings(), JSON.stringify(saved)).catch(() => {});

/** The .app folder on a Mac, or the folder with the program on Windows. */
const home = () =>
  process.platform === 'darwin' ? path.resolve(process.execPath, '../../..') : path.dirname(process.execPath);
/** A copy that was not installed, such as the single-file version or one run from source, cannot replace itself. */
async function replaceable() {
  if (!app.isPackaged) return false;
  if (process.platform === 'win32')
    return !process.env.PORTABLE_EXECUTABLE_FILE && existsSync(path.join(home(), 'Uninstall.exe'));
  // A Mac runs a freshly downloaded app from a hidden read-only copy until someone moves it to Applications.
  if (process.platform !== 'darwin' || !home().endsWith('.app') || home().includes('/AppTranslocation/')) return false;
  return Promise.all([home(), path.dirname(home())].map((p) => fs.access(p, constants.W_OK))).then(
    () => true,
    () => false,
  );
}

export function current(): Update {
  const { ready } = saved,
    stuck = !!ready && ready.tries >= TRIES;
  return {
    phase: stuck ? 'manual' : ready ? 'ready' : phase,
    version: ready?.version ?? found?.version ?? app.getVersion(),
    current: app.getVersion(),
    auto: saved.auto,
  };
}
/** Where to download the version that the notice is about. */
export const page = () => `${REPO}/releases/tag/v${saved.ready?.version ?? found?.version ?? app.getVersion()}`;
function set(p: Update['phase']) {
  phase = p;
  tell(current());
}

// ---------- finding and downloading ----------
async function digest(file: string) {
  const h = createHash('sha256');
  for await (const part of createReadStream(file)) h.update(part);
  return h.digest('hex');
}
async function download(file: NonNullable<Release['file']>, to: string) {
  const stop = new AbortController();
  let timer = setTimeout(() => stop.abort(), STALLED);
  const out = await fs.open(to, 'w');
  try {
    const r = await net.fetch(file.url, { signal: stop.signal, cache: 'no-store' });
    if (!r.ok || !r.body) throw new Error(`The download failed (${r.status}).`);
    const hash = createHash('sha256'),
      reader = r.body.getReader();
    let size = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      clearTimeout(timer);
      timer = setTimeout(() => stop.abort(), STALLED);
      size += value.length;
      if (size > file.size) throw new Error('The download is larger than it should be.');
      hash.update(value);
      await out.writeFile(value);
    }
    if (hash.digest('hex') !== file.sha256) throw new Error('The download was damaged.');
  } finally {
    clearTimeout(timer);
    stop.abort();
    await out.close();
  }
}
/** Takes the app out of the disk image, so that only a quick swap is left for when the app closes. */
async function unpack(dmg: string, to: string) {
  const mount = await fs.mkdtemp(path.join(app.getPath('temp'), 'infinigram-'));
  await run('/usr/bin/hdiutil', ['attach', dmg, '-nobrowse', '-readonly', '-mountpoint', mount]);
  try {
    await run('/usr/bin/ditto', [path.join(mount, 'Infinigram.app'), to]);
  } finally {
    await run('/usr/bin/hdiutil', ['detach', mount, '-force']).catch(() => {});
    await fs.rmdir(mount).catch(() => {});
  }
  await verifyApp(to);
}
const verifyApp = (p: string) => run('/usr/bin/codesign', ['--verify', '--deep', '--strict', p]);
/** Empties the folder, except for the update that is ready. */
async function tidy() {
  const names = await fs.readdir(folder()).catch(() => [] as string[]);
  for (const n of names)
    if (n !== path.basename(saved.ready?.path ?? ''))
      await fs.rm(path.join(folder(), n), { recursive: true, force: true }).catch(() => {});
}

/** GitHub lists the latest releases first. Many dev versions can come after the last stable one, so it may be pages down. */
async function latest() {
  const from = testFeed ? new URL('/', testFeed).href : undefined;
  for (let page = 1; page <= PAGES; page++) {
    const list = await releases(page),
      best = newest(list, process.platform, app.getVersion(), from);
    if (best || (list as unknown[]).length < PER_PAGE) return best;
  }
  return null;
}
async function releases(page: number): Promise<unknown> {
  const url = new URL(testFeed || FEED);
  url.searchParams.set('page', String(page));
  const r = await net.fetch(url.href, {
    headers: { accept: 'application/vnd.github+json' },
    cache: 'no-store',
    signal: AbortSignal.timeout(30_000),
  });
  if (!r.ok) throw new Error(`GitHub answered ${r.status}.`);
  return r.json();
}

async function look() {
  if (!saved.ready) set('checking');
  found = await latest();
  if (!found || !newer(found.version, saved.ready?.version ?? app.getVersion()))
    return set(saved.ready ? phase : 'newest');
  const { file, version } = found;
  if (!file || !(await replaceable())) return set('manual');
  set('downloading');
  await fs.mkdir(folder(), { recursive: true });
  await tidy();
  const part = path.join(folder(), 'part');
  await download(file, part);
  let to = path.join(folder(), file.name);
  if (process.platform === 'darwin') {
    to = path.join(folder(), `Infinigram-${version}.app`);
    await unpack(part, to);
  } else await fs.rename(part, to);
  saved.ready = { version, path: to, sha256: file.sha256, tries: 0 };
  await keep();
  await tidy();
  set('ready');
}
/** Never fails: what went wrong shows in the phase. */
export function check(): Promise<void> {
  busy ??= look()
    .catch((err) => {
      console.error('Update:', err);
      set('failed');
    })
    .finally(() => (busy = null));
  return busy;
}
export function setAuto(on: boolean) {
  saved.auto = on;
  void keep();
  if (automatic()) void check();
}

/** Call once the app is ready. */
export async function startUpdates(changed: (u: Update) => void) {
  try {
    saved = { ...saved, ...JSON.parse(readFileSync(settings(), 'utf8')) };
  } catch {
    /* the first launch */
  }
  tell = changed;
  // An update from last time: installed by now, or still waiting, for example because the computer was shut down.
  const { ready } = saved;
  if (ready) {
    const intact =
      newer(ready.version, app.getVersion()) &&
      (await replaceable()) &&
      (await (process.platform === 'darwin' ? verifyApp(ready.path) : digest(ready.path)).then(
        (d) => typeof d !== 'string' || d === ready.sha256,
        () => false,
      ));
    if (!intact) {
      saved.ready = null;
      await keep();
    }
    set(phase);
  }
  await tidy();
  // Shutting down leaves no time to install, and being cut off half-way could damage the app.
  if (process.platform === 'darwin') powerMonitor.on('shutdown', () => (shuttingDown = true));
  const auto = () => automatic() && void check();
  setTimeout(auto, testFeed ? 0 : FIRST);
  setInterval(auto, EVERY);
}
export const shutdown = (now: boolean) => (shuttingDown = now);

// ---------- installing ----------
/** Closes the app and opens the new version. The person may still choose to stay, because of unsaved changes. */
export function restart() {
  if (current().phase !== 'ready') return;
  restarting = true;
  app.quit();
}
export const isRestarting = () => restarting;
export const stay = () => void (restarting = false);

// Waits until the app is closed, then swaps the two. If the new one cannot be put in place, the old one goes back.
const SWAP = `
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$4"
if mv "$2" "$4"; then
  if mv "$3" "$2"; then rm -rf "$4"; else rm -rf "$2"; mv "$4" "$2"; fi
fi
if [ "$5" = 1 ]; then open "$2"; fi
`;
/** Call when the app is about to end. */
export function install() {
  const { ready } = saved;
  if (!ready || shuttingDown || current().phase !== 'ready') return;
  ready.tries++;
  try {
    writeFileSync(settings(), JSON.stringify(saved)); // there is no time left for anything that waits
  } catch {
    return; // without a count, an update that never works would be tried forever
  }
  const options = { detached: true, stdio: 'ignore', cwd: folder() } as const;
  if (process.platform === 'win32') {
    // The installer wants its folder last and without quotes, even when it has spaces.
    const args = ['/S', '/UPDATE', ...(restarting ? ['/RELAUNCH'] : []), `/D=${home()}`];
    spawn(ready.path, args, { ...options, argv0: `"${ready.path}"`, windowsVerbatimArguments: true }).unref();
  } else {
    const old = path.join(folder(), 'old.app');
    const args = ['-c', SWAP, 'sh', String(process.pid), home(), ready.path, old, restarting ? '1' : '0'];
    spawn('/bin/sh', args, options).unref();
  }
}
