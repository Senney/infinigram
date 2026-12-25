// The desktop shell: window, menus and disk. The page never touches the disk; it can only ask for what is in preload.ts.
import {
  BrowserWindow,
  Menu,
  app,
  dialog,
  ipcMain,
  session as browser,
  shell,
  type MenuItemConstructorOptions,
} from 'electron';
import fs from 'node:fs/promises';
import path from 'node:path';
import type { AiSetup, Answer, Ask, Command, Opened, Recent } from '../src/desktop';
import { startLink, stopLink } from './link';
import { placePage } from './place';
import { REPO } from './release';
import * as update from './update';

const TYPES = [{ name: 'Infinigram diagram', extensions: ['izd', 'json'] }];
let win: BrowserWindow | null = null;
/** The file the diagram belongs to, and when it was last written by us or read. */
let file: string | null = null;
let stamp = 0;
let dirty = false;
let closing = false;
let ready = false;
let waiting: string | null = null; // a file to open once the page is up

// ---------- what is remembered between launches ----------
interface Session {
  file: string | null;
  stamp: number;
  dirty: boolean;
  recent: string[];
  /** AI apps on this computer may read the open diagram and suggest changes. */
  ai: boolean;
}
const home = (name: string) => path.join(app.getPath('userData'), name);
let session: Session = { file: null, stamp: 0, dirty: false, recent: [], ai: true };
/** Writes beside the target and then swaps, so a crash half-way never damages the old file. */
let queue: Promise<unknown> = Promise.resolve();
function write(to: string, data: string | Uint8Array): Promise<void> {
  const job = queue.then(async () => {
    const tmp = to + '.saving';
    await fs.writeFile(tmp, data);
    await fs.rename(tmp, to);
  });
  queue = job.catch(() => {});
  return job;
}
function remember() {
  session = { ...session, file, stamp, dirty };
  void write(home('session.json'), JSON.stringify(session)).catch(() => {});
}
function addRecent(p: string) {
  session.recent = [p, ...session.recent.filter((q) => q !== p)].slice(0, 10);
  app.addRecentDocument(p);
}

const title = () => win?.setTitle(`${dirty ? '• ' : ''}${file ? path.basename(file) : 'Untitled'} - Infinigram`);
const modified = async (p: string) => (await fs.stat(p)).mtimeMs;
async function read(p: string): Promise<Opened> {
  const text = await fs.readFile(p, 'utf8').catch(() => {
    throw new Error(`${path.basename(p)} could not be found.`);
  });
  let ok = false;
  try {
    ok = Array.isArray(JSON.parse(text)?.root?.kids);
  } catch {
    /* not JSON */
  }
  if (!ok) throw new Error(`${path.basename(p)} is not a diagram file.`);
  return { name: path.basename(p), path: p, text };
}
async function belongsTo(p: string) {
  file = p;
  stamp = await modified(p);
  dirty = false;
  addRecent(p);
  remember();
  title();
}

ipcMain.handle('start', async () => {
  ready = true;
  if (waiting) {
    win?.webContents.send('open-path', waiting);
    waiting = null;
  }
  const known = await fs
    .readFile(home('session.json'), 'utf8')
    .then(
      (t) => {
        session = { ...session, ...JSON.parse(t) };
        return true;
      },
      () => false, // the first launch
    )
    .catch(() => false);
  void placeServer().catch((err) => console.error('The MCP server could not be put in place:', err));
  void setLink().catch((err) => console.error('AI apps cannot connect:', err));
  if (!known) return null;
  const draft = async () => {
    try {
      return await fs.readFile(home('draft.json'), 'utf8');
    } catch {
      return undefined;
    }
  };
  if (session.dirty || !session.file) {
    const text = await draft();
    if (!text) return null;
    file = session.file;
    stamp = session.stamp;
    dirty = session.dirty;
    title();
    return { draft: text, dirty };
  }
  try {
    const f = await read(session.file);
    await belongsTo(session.file);
    return { file: f };
  } catch {
    return null;
  }
});
ipcMain.handle('recent', async (): Promise<Recent[]> => {
  const there = await Promise.all(
    session.recent.map((p) =>
      fs.access(p).then(
        () => true,
        () => false,
      ),
    ),
  );
  return session.recent.filter((_, i) => there[i]).map((p) => ({ name: path.basename(p), path: p }));
});
ipcMain.handle('open', async (_, wanted?: string) => {
  let p = wanted;
  if (!p) {
    const r = await dialog.showOpenDialog(win!, { filters: TYPES, properties: ['openFile'] });
    if (r.canceled) return null;
    p = r.filePaths[0];
  }
  const f = await read(p);
  await belongsTo(p);
  return f;
});
ipcMain.handle('save', async (_, text: string, name: string, as: boolean) => {
  let to = file;
  try {
    if (to && !as && (await modified(to).catch(() => 0)) > stamp + 1) {
      const { response } = await dialog.showMessageBox(win!, {
        type: 'warning',
        message: `${path.basename(to)} was changed by another program.`,
        detail: 'Saving now replaces those changes.',
        buttons: ['Replace', 'Save a copy…', 'Cancel'],
        defaultId: 1,
        cancelId: 2,
      });
      if (response === 2) return null;
      if (response === 1) as = true;
    }
    if (!to || as) {
      const r = await dialog.showSaveDialog(win!, { defaultPath: to ?? name, filters: TYPES });
      if (r.canceled) return null;
      to = r.filePath;
    }
    await write(to, String(text));
    await belongsTo(to);
    if (closing) win?.destroy();
    return path.basename(to);
  } finally {
    closing = false;
    if (win) update.stay(); // the save was called off, so the window is still here
  }
});
ipcMain.handle('export', async (_, bytes: Uint8Array, name: string) => {
  const ext = path.extname(name).slice(1),
    what = ext === 'html' ? 'Web page' : ext.toUpperCase() + ' picture',
    r = await dialog.showSaveDialog(win!, {
      defaultPath: name,
      filters: [{ name: what, extensions: [ext] }],
    });
  if (r.canceled) return null;
  await write(r.filePath, bytes);
  return path.basename(r.filePath);
});
ipcMain.handle('place', (_, html: string, name: string, wanted: string, replace: boolean) =>
  placePage(String(html), path.basename(String(name)), app.getPath('downloads'), String(wanted), replace === true),
);
ipcMain.handle('draft', async (_, text: string) => {
  await write(home('draft.json'), String(text));
  remember();
});
ipcMain.on('dirty', (_, d) => {
  dirty = !!d;
  title();
  if (!dirty) remember();
});
ipcMain.on('forget', () => {
  file = null;
  stamp = 0;
  dirty = false;
  title();
  remember();
});

// ---------- AI apps ----------
// The MCP server is a separate small program that Claude starts. It is copied out of the app to a place that stays put,
// because the single-file version of the app unpacks itself somewhere new each time.
const SERVER = 'server.cjs',
  EXTENSION = 'infinigram.mcpb';
const asks = new Map<number, (a: Answer) => void>();
let lastAsk = 0;
function ask(a: Ask): Promise<Answer> {
  if (!win || !ready) return Promise.resolve({ text: 'No diagram is open in Infinigram.', error: true });
  const id = ++lastAsk;
  return new Promise((done) => {
    const answer = (x: Answer) => {
      clearTimeout(timer);
      asks.delete(id);
      done(x);
    };
    const timer = setTimeout(() => answer({ text: 'The diagram app did not answer in time.', error: true }), 70000);
    asks.set(id, answer);
    win!.webContents.send('ask', id, a);
  });
}
ipcMain.on('answer', (_, id: number, a: Answer) => asks.get(id)?.(a));
async function placeServer() {
  await fs.mkdir(home('mcp'), { recursive: true });
  for (const name of [SERVER, EXTENSION])
    await write(home(path.join('mcp', name)), await fs.readFile(path.join(__dirname, name)));
}
const setLink = async () => (session.ai ? startLink(app.getPath('userData'), ask) : stopLink());
ipcMain.handle('ai', (): AiSetup => ({
  allowed: session.ai,
  command: `claude mcp add --scope user infinigram -- node "${home(path.join('mcp', SERVER))}"`,
}));
ipcMain.handle('allow-ai', async (_, on: boolean) => {
  session.ai = !!on;
  remember();
  await setLink();
});
ipcMain.handle('add-to-claude', async (_, how: 'open' | 'show') => {
  const file = home(path.join('mcp', EXTENSION));
  if (how === 'open') return shell.openPath(file);
  shell.showItemInFolder(file);
  return '';
});
app.on('will-quit', stopLink);

// ---------- updates ----------
ipcMain.handle('update', () => update.current());
ipcMain.handle('update-check', async () => {
  await update.check();
  return update.current();
});
ipcMain.on('update-auto', (_, on) => update.setAuto(!!on));
ipcMain.on('update-restart', update.restart);
ipcMain.on('update-page', () => void shell.openExternal(`${REPO}/releases/latest`));
app.on('will-quit', update.install);

// ---------- window and menus ----------
/** For tests: draws off screen, so nothing appears, takes focus or waits for an answer. */
const hidden = app.commandLine.hasSwitch('hidden');
if (hidden)
  process.on('uncaughtException', (err) => {
    console.error(err);
    app.exit(1);
  });
function create() {
  ready = false;
  win = new BrowserWindow({
    width: 1400,
    height: 900,
    minWidth: 420,
    minHeight: 400,
    backgroundColor: '#e7e4df',
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      spellcheck: false,
      offscreen: hidden,
    },
  });
  if (!hidden) win.once('ready-to-show', () => win?.show());
  void win.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));
  win.on('page-title-updated', (e) => e.preventDefault());
  title();
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith('https://')) void shell.openExternal(url);
    return { action: 'deny' };
  });
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.webContents.session.setPermissionRequestHandler((_, permission, done) =>
    done(permission === 'clipboard-sanitized-write'),
  );
  win.on('closed', () => {
    win = null;
    if (update.isRestarting()) app.quit(); // a Mac app would stay open without a window
  });
  win.on('query-session-end', () => update.shutdown(true));
  win.on('session-end', () => update.shutdown(true));
  win.on('focus', () => update.shutdown(false)); // the shutdown was called off
  win.on('close', (e) => {
    if (!dirty || !win) return;
    if (hidden) return;
    e.preventDefault();
    const choice = dialog.showMessageBoxSync(win, {
      type: 'question',
      message: 'Save your changes before closing?',
      buttons: ['Save', "Don't save", 'Cancel'],
      defaultId: 0,
      cancelId: 2,
    });
    if (choice === 1) {
      dirty = false;
      remember();
      if (!file) void queue.then(() => fs.rm(home('draft.json'), { force: true })); // it was never in a file, so let it go
      setTimeout(() => void queue.then(() => win?.destroy()), 50);
    } else if (choice === 0) {
      closing = true;
      send('save')();
    } else update.stay();
  });
}
const send = (c: Command) => () => win?.webContents.send('command', c);
function menus() {
  const mac = process.platform === 'darwin';
  // The page handles these shortcuts itself, so that they mean the right thing while typing. They are only shown here.
  const item = (label: string, accelerator: string | undefined, c: Command): MenuItemConstructorOptions => ({
    label,
    accelerator,
    registerAccelerator: false,
    click: send(c),
  });
  Menu.setApplicationMenu(
    Menu.buildFromTemplate([
      ...(mac ? [{ role: 'appMenu' } as MenuItemConstructorOptions] : []),
      {
        label: 'File',
        submenu: [
          item('New…', 'CmdOrCtrl+N', 'new'),
          item('Open…', 'CmdOrCtrl+O', 'open'),
          { type: 'separator' },
          item('Save', 'CmdOrCtrl+S', 'save'),
          item('Save as…', 'CmdOrCtrl+Shift+S', 'saveas'),
          { type: 'separator' },
          item('Import a database schema…', undefined, 'sql'),
          item('Export as interactive HTML…', undefined, 'html'),
          item('Export this view as SVG…', undefined, 'svg'),
          item('Export this view as PNG…', undefined, 'png'),
          { type: 'separator' },
          item('Connect Claude…', undefined, 'connect'),
          { type: 'separator' },
          { role: mac ? 'close' : 'quit' },
        ],
      },
      {
        label: 'Edit',
        submenu: [
          item('Undo', 'CmdOrCtrl+Z', 'undo'),
          item('Redo', 'CmdOrCtrl+Shift+Z', 'redo'),
          { type: 'separator' },
          { role: 'cut' },
          { role: 'copy' },
          { role: 'paste' },
          { type: 'separator' },
          item('Tidy this level', 'Shift+T', 'tidy'),
          item('Find…', 'CmdOrCtrl+K', 'find'),
        ],
      },
      {
        label: 'View',
        submenu: [item('Fit everything', '0', 'fit'), { role: 'togglefullscreen' }, { role: 'toggleDevTools' }],
      },
      {
        label: 'Help',
        submenu: [item('Keyboard shortcuts', undefined, 'keys'), item('Check for updates', undefined, 'update')],
      },
    ]),
  );
}

// ---------- opening files from the desktop ----------
const fromArgs = (args: string[]) => args.slice(1).find((a) => /\.izd$/i.test(a)) ?? null;
function openPath(p: string | null) {
  if (!p) return;
  p = path.resolve(p);
  if (win && ready) win.webContents.send('open-path', p);
  else waiting = p;
}
app.on('open-file', (e, p) => {
  e.preventDefault();
  openPath(p);
  if (app.isReady() && !win) create();
});
// Two copies running at once would overwrite each other's recovery file, so a second launch hands over to the first.
if (!app.requestSingleInstanceLock()) app.quit();
else {
  openPath(fromArgs(process.argv));
  app.on('second-instance', (_, args, cwd) => {
    if (win?.isMinimized()) win.restore();
    win?.focus();
    const p = fromArgs(args);
    if (p) openPath(path.resolve(cwd, p));
  });
  void app.whenReady().then(() => {
    // Nothing goes online except the check for updates. Turning spell-check off for the window is not enough: Electron still fetches a dictionary
    // from Google at launch unless the list of languages is empty too.
    browser.defaultSession.setSpellCheckerLanguages([]);
    menus();
    create();
    void update.startUpdates((u) => win?.webContents.send('update', u));
    app.on('activate', () => {
      if (!win) create();
    });
  });
  app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit();
  });
}
