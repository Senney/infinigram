// Opening, saving, recovering and exporting. In the desktop app window.desktop does the disk work; in a browser, downloads do.
import { openFind, toggle } from './browse';
import { fly, frame, look, stop } from './camera';
import { importSql } from './edit';
import type { Command, Desktop } from './desktop';
import { readFile } from './convert';
import type { DiagramData } from './model';
import { openConnect } from './link';
import { forgetPictures, toPng, toSvg } from './paint';
import { addIcons, field, toast } from './panels';
import sample from './sample.json';
import { guard, load, onChange, real, redo, store, undo } from './store';
import { tidy } from './edit';
import { $, el, prefs } from './util';

const desktop: Desktop | undefined = window.desktop;
const KEY = 'zoom-diagram-v2'; // where a browser keeps its copy; the prototype used the same place
let downloads: { save(f: { filename: string; data: string | Blob }): Promise<unknown> } | null = null;
const dialog = (id: string) => $<HTMLDialogElement>(id);
const message = (err: unknown, or: string) =>
  ((err as Error)?.message || or).replace(/^Error invoking remote method '\w+': (Error: )?/, '');
const fileName = () =>
  real()
    .root.name.replace(/[^\p{L}\p{N}_\- ]+/gu, '')
    .trim() || 'Diagram';

// ---------- keeping a copy ----------
let timer = 0,
  tooBig = false;
const big = () => real().byId.size > 20000;
function keep() {
  clearTimeout(timer);
  timer = 0;
  if (desktop) return void desktop.draft(JSON.stringify(real())).catch(() => {});
  if (big()) return;
  const ok = prefs.set(KEY, JSON.stringify(real()));
  if (!ok && !tooBig) toast('This diagram is too large for the automatic copy. Use Menu, then Save.');
  tooBig = !ok;
}
function keepSoon() {
  clearTimeout(timer);
  timer = window.setTimeout(keep, big() ? 5000 : 500);
}

// ---------- opening ----------
function show(data: DiagramData, dirty: boolean) {
  stop();
  load(data, dirty);
  forgetPictures();
  look(frame(store.D.root));
}
const blank = (): DiagramData => ({
  root: { id: 'root', kind: 'system', name: 'Untitled', desc: '', code: '', x: 0, y: 0, w: 1000, h: 640, kids: [] },
  edges: [],
  assets: { ...store.D?.assets },
}); // your icons come along
const example = () => structuredClone(sample) as unknown as DiagramData;

/** Asks what to do with unsaved changes. Resolves to false if the person wants to stay. */
async function mayLeave(): Promise<boolean> {
  if (!store.dirty) return true;
  const d = dialog('unsaved');
  if (d.open) return false;
  d.returnValue = 'cancel';
  d.showModal();
  await new Promise((r) => d.addEventListener('close', r, { once: true }));
  return d.returnValue === 'no' || (d.returnValue === 'save' && (await save()));
}
async function replace(data: () => DiagramData) {
  if (!(await mayLeave())) return false;
  desktop?.forget();
  show(data(), false);
  keep();
  dialog('start').close();
  return true;
}
function openText(text: string, name: string) {
  let data: DiagramData;
  try {
    data = JSON.parse(text);
  } catch {
    throw new Error(`${name} is not a diagram file.`);
  }
  show(data, false);
  if (!desktop) keep();
  dialog('start').close();
  toast('Opened ' + name);
}
async function openFile(path?: string) {
  if (!(await mayLeave())) return;
  if (!desktop) return $('file').click();
  try {
    const f = await desktop.open(path);
    if (f) openText(f.text, f.name);
  } catch (err) {
    toast(message(err, 'That file could not be opened.'));
  }
}

// ---------- saving ----------
let saving = false;
async function save(as = false): Promise<boolean> {
  if (saving) return false;
  saving = true;
  const D = real(),
    rev = D.rev,
    text = JSON.stringify(D);
  try {
    if (desktop) {
      const name = await desktop.save(text, fileName() + '.izd', as);
      if (!name) return false;
      toast('Saved ' + name);
    } else if (downloads) await downloads.save({ filename: fileName() + '.izd', data: text });
    else if (!download(new Blob([text], { type: 'application/json' }), fileName() + '.izd')) return false;
    if (real() === D && D.rev === rev) store.dirty = false; // unless something changed while the save window was open
    desktop?.dirty(store.dirty);
    return true;
  } catch (err) {
    toast('Not saved: ' + message(err, 'it was declined'));
    return false;
  } finally {
    saving = false;
  }
}
function download(b: Blob, name: string) {
  const a = el('a', { href: URL.createObjectURL(b), download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  return true;
}
/** The whole diagram as one page that anyone can open and explore, but not change. */
async function toHtml() {
  const [{ page }, { fontCss }, { default: viewer }] = await Promise.all([
    import('./page'),
    import('./fontcss'),
    import('virtual:viewer'),
  ]);
  return page(real(), viewer, fontCss);
}
async function exportAs(kind: 'svg' | 'png' | 'html') {
  try {
    const make = {
      svg: async () => new Blob([toSvg((await import('./fontcss')).fontCss)], { type: 'image/svg+xml' }),
      png: () => toPng(),
      html: async () => new Blob([await toHtml()], { type: 'text/html' }),
    };
    const b = await make[kind](),
      name = `${fileName()}.${kind}`;
    if (desktop) {
      const r = await desktop.export(new Uint8Array(await b.arrayBuffer()), name);
      if (r) toast('Saved ' + r);
    } else if (downloads) await downloads.save({ filename: name, data: b });
    else download(b, name);
  } catch (err) {
    toast('Not exported: ' + message(err, 'it was declined'));
  }
}

// ---------- SQL ----------
function askSql(text = '', name = 'Database') {
  field('sqltext').value = text;
  field('sqlname').value = name;
  $('sqlerr').textContent = '';
  dialog('sql').showModal();
  $('sqltext').focus();
}
async function readSql(f: File) {
  const text = await readFile(f, 'readAsText'),
    name = f.name.replace(/\.\w+$/, '');
  if (dialog('sql').open) {
    field('sqltext').value = text;
    field('sqlname').value = name;
    $('sqlerr').textContent = '';
  } else askSql(text, name);
}
/** Files dropped or pasted onto the canvas. */
export async function takeFiles(files: File[], at?: [number, number]) {
  const diagram = files.find((f) => /\.(izd|json)$/i.test(f.name)),
    sql = files.find((f) => /\.(sql|ddl)$/i.test(f.name));
  if (diagram) {
    if (!(await mayLeave())) return;
    try {
      const text = await readFile(diagram, 'readAsText');
      openText(text, diagram.name);
      desktop?.forget();
      keep();
    } catch (err) {
      toast(message(err, 'That file could not be opened.'));
    }
  } else if (store.truth) guard.blocked();
  else if (sql) await readSql(sql);
  else await addIcons(files, at);
}

// ---------- the start window ----------
async function start() {
  const list = desktop ? await desktop.recent() : [];
  $('recent').replaceChildren(
    ...(list.length
      ? [
          el('h2', { textContent: 'Recent' }),
          ...list
            .slice(0, 5)
            .map((r) =>
              el(
                'button',
                { title: r.path, onclick: () => void openFile(r.path) },
                r.name,
                el('small', { textContent: r.path }),
              ),
            ),
        ]
      : []),
  );
  if (!dialog('start').open) dialog('start').showModal();
}

export async function initFiles() {
  window.claude?.use?.('downloads').then(
    (d) => (downloads = d),
    () => {},
  );
  onChange((what) => {
    if (what === 'edit') {
      desktop?.dirty(true);
      keepSoon();
    } else if (what === 'load') desktop?.dirty(store.dirty);
  });
  addEventListener('pagehide', () => {
    if (timer && !desktop) keep();
  });
  addEventListener('beforeunload', (e) => {
    if (!desktop && store.dirty && big()) e.preventDefault();
  });

  const menu = (id: string, f: () => unknown) =>
    ($(id).onclick = () => {
      toggle('menu', false);
      f();
    });
  menu('mnew', start);
  menu('mopen', () => openFile());
  menu('msave', () => save());
  menu('msaveas', () => save(true));
  $('msaveas').hidden = !desktop;
  menu('msvg', () => exportAs('svg'));
  menu('mpng', () => exportAs('png'));
  menu('mhtml', () => exportAs('html'));
  menu('msql', () => askSql());
  menu('mconnect', openConnect);
  $('mconnect').hidden = !desktop;
  $('sblank').onclick = () => void replace(blank);
  $('ssample').onclick = () => void replace(example);
  $('ssql').onclick = async () => {
    if (await replace(blank)) askSql();
  };
  $('sopen').onclick = () => void openFile();
  $('sqlno').onclick = () => dialog('sql').close();
  $('sqlfile').onclick = () => $('sqlpick').click();
  $('sqlpick').onchange = () => {
    const f = field('sqlpick').files![0];
    field('sqlpick').value = '';
    if (f) void readSql(f);
  };
  $('sqlgo').onclick = () => {
    try {
      importSql(field('sqltext').value, field('sqlname').value.trim() || 'Database');
      dialog('sql').close();
    } catch (err) {
      $('sqlerr').textContent = message(err, 'That could not be read.');
    }
  };
  for (const b of dialog('unsaved').querySelectorAll('button')) b.onclick = () => dialog('unsaved').close(b.value);
  $('file').onchange = async () => {
    const f = field('file').files![0];
    field('file').value = '';
    if (f)
      try {
        openText(await readFile(f, 'readAsText'), f.name);
      } catch (err) {
        toast(message(err, 'That file could not be opened.'));
      }
  };

  const list: Record<Command, () => unknown> = {
    new: start,
    open: () => openFile(),
    save: () => save(),
    saveas: () => save(true),
    undo,
    redo,
    sql: () => askSql(),
    svg: () => exportAs('svg'),
    png: () => exportAs('png'),
    html: () => exportAs('html'),
    find: openFind,
    fit: () => {
      stop();
      void fly(store.D.root);
    },
    tidy,
    keys: () => dialog('keys').showModal(),
    connect: openConnect,
  };
  desktop?.onCommand((c) => {
    if (c === 'save' || !document.querySelector('dialog[open]')) list[c]?.();
  });
  // A file opened from the desktop waits until the last diagram is back. Otherwise that one could replace it on a slow computer.
  let restoring = true;
  let asked: string | undefined;
  desktop?.onOpen((path) => {
    if (restoring) asked = path;
    else void openFile(path);
  });

  // Bring back what was open last time. If there is nothing, show the sample behind the start window.
  let restored = false;
  try {
    if (desktop) {
      const s = await desktop.start();
      if (s?.draft) {
        load(JSON.parse(s.draft), !!s.dirty);
        restored = true;
      } else if (s?.file) {
        load(JSON.parse(s.file.text));
        restored = true;
      }
    } else {
      const text = prefs.get(KEY);
      if (text) {
        load(JSON.parse(text), true);
        restored = true;
      }
    }
  } catch {
    toast('The last diagram could not be read, so it was not opened.');
  }
  if (!restored) {
    load(example());
    void start();
  }
  restoring = false;
  if (asked) void openFile(asked);
}
export const commands = { save, openFile, start };
