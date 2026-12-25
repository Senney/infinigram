import { carried, shifted } from './bend';
import { openFind, popOpen, toggle } from './browse';
import { fly, pan, space, stop, view, zoomAt } from './camera';
import { duplicate, fromClip, group, pasteText, remove, roots, stack, tidy, toClip } from './edit';
import { here } from './geometry';
import { commands, takeFiles } from './files';
import { isLeaf } from './library';
import type { Op } from './model';
import { isTool, picking, rename, setIconFor, setTool, toast, ui } from './panels';
import { pointer } from './pointer';
import { change, redo, select, store, undo, up } from './store';
import { $ } from './util';

const canvas = $('c');
const inField = (t: EventTarget | null) => t instanceof Element && /INPUT|TEXTAREA|SELECT/.test(t.tagName);
const dialogOpen = () => !!document.querySelector('dialog[open]');

function escape(field: boolean) {
  if (popOpen()) {
    toggle('find', false);
    canvas.focus();
  } else if (picking()) setIconFor(null);
  else if (field) canvas.focus();
  else if (ui.tool !== 'v') setTool('v');
  else if (store.S.length || store.edge) select([]);
  else {
    const p = up(here());
    stop();
    if (p) void fly(p);
  }
}

function keydown(e: KeyboardEvent) {
  if (dialogOpen()) return;
  const k = e.key.toLowerCase(),
    m = e.ctrlKey || e.metaKey,
    field = inField(e.target);
  const anywhere: Record<string, () => unknown> = {
    k: openFind,
    s: () => commands.save(e.shiftKey),
    o: () => commands.openFile(),
    n: () => commands.start(),
  };
  if (m && anywhere[k]) {
    e.preventDefault();
    anywhere[k]();
    return;
  }
  if (k === 'escape') return escape(field);
  if (field || (e.target instanceof HTMLButtonElement && (k === 'enter' || k === ' '))) return;
  if (k === ' ') {
    e.preventDefault();
    pointer.space = true;
    canvas.style.cursor = 'grab';
    return;
  }
  if (m) {
    const act = {
      z: () => (e.shiftKey ? redo() : undo()),
      y: redo,
      d: duplicate,
      g: group,
      a: () => select(here().kids),
    }[k];
    if (act) {
      e.preventDefault();
      act();
    }
    return;
  }
  const n = store.S.length === 1 ? store.S[0] : null,
    { W, H } = view;
  if (e.shiftKey && k === 't') tidy();
  else if (isTool(k)) setTool(k);
  else if (k === 'delete' || k === 'backspace') remove();
  else if (k === 'f2' && n) {
    e.preventDefault();
    rename(n);
  } else if (k === 'enter' && n) {
    e.preventDefault();
    if (isLeaf(n.kind)) rename(n);
    else {
      stop();
      select([]);
      void fly(n);
    }
  } else if (k === '+' || k === '=') zoomAt(W / 2, H / 2, 1.3);
  else if (k === '-') zoomAt(W / 2, H / 2, 1 / 1.3);
  else if (k === '0') {
    stop();
    void fly(store.D.root);
  } else if (k === ']') stack(true);
  else if (k === '[') stack(false);
  else if (k.startsWith('arrow')) {
    e.preventDefault();
    const s = e.shiftKey ? 20 : 1,
      dx = +(k === 'arrowright') - +(k === 'arrowleft'),
      dy = +(k === 'arrowdown') - +(k === 'arrowup');
    if (store.S.length)
      change(
        [
          ...carried(roots()).map(({ e, via, k }): Op => ({
            t: 'eset',
            id: e.id,
            v: { via: shifted(via, dx * s, dy * s, k) },
          })),
          ...roots().map((q): Op => {
            const u = space(up(q)!).k;
            return { t: 'set', id: q.id, v: { x: q.x + (dx * s) / u, y: q.y + (dy * s) / u } };
          }),
        ],
        'nudge' + store.S.map((q) => q.id),
      );
    else {
      stop();
      pan(-dx * 70, -dy * 70);
    }
  }
}

function paste(e: ClipboardEvent) {
  if (inField(e.target) || dialogOpen() || !e.clipboardData) return;
  e.preventDefault();
  const files = [...e.clipboardData.files],
    text = e.clipboardData.getData('text/plain');
  if (files.length) return void takeFiles(files, pointer.at);
  if (!text) return;
  if (text.startsWith('{"zoomDiagramClip"'))
    try {
      return fromClip(JSON.parse(text).zoomDiagramClip, ...pointer.at);
    } catch {
      return toast('That copied content could not be pasted.');
    }
  pasteText(text, ...pointer.at);
}

export function initKeys() {
  addEventListener('keydown', keydown);
  addEventListener('keyup', (e) => {
    if (e.key === ' ') {
      pointer.space = false;
      setTool(ui.tool);
    }
  });
  addEventListener('blur', () => (pointer.space = false));
  for (const kind of ['copy', 'cut'] as const)
    addEventListener(kind, (e) => {
      if (inField(e.target) || dialogOpen()) return;
      const c = toClip();
      if (!c) return;
      e.clipboardData!.setData('text/plain', c);
      e.preventDefault();
      if (kind === 'cut') remove();
    });
  addEventListener('paste', paste);
  addEventListener('dragover', (e) => e.preventDefault());
  addEventListener('drop', (e) => {
    e.preventDefault();
    if (e.dataTransfer?.files.length) void takeFiles([...e.dataTransfer.files], [e.clientX, e.clientY]);
  });
}
