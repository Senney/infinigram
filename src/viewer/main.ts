// The page inside an exported HTML file: look around a diagram, change nothing. It shares the drawing, camera and
// outline code with the editor, and has none of the editing code. build/viewer.ts turns it into one script.
import '../style.css';
import './style.css';
import { countLinks, forgetPlaces, listTree, openFind, popOpen, reveal, search, toggle, tour } from '../browse';
import { fly, frame, isFitted, look, pan, stop, view, wheel, zoomAt } from '../camera';
import { here, hit, hitEdge, movable, openness, rect } from '../geometry';
import { isInk, isLeaf, labelOf } from '../kinds';
import { linksOf } from '../links';
import type { Box, DiagramData } from '../model';
import { ICONS } from '../paint';
import { load, onChange, select, store, up } from '../store';
import { g, measureWindow, render, ring, startStage } from '../stage';
import { P, readTheme, setTheme } from '../theme';
import { $, prefs } from '../util';

const canvas = $<HTMLCanvasElement>('c');
const flyTo = (n: Box) => {
  stop();
  void fly(n);
};
const zoomBy = (z: number) => zoomAt(view.W / 2, view.H / 2, z);

function marks() {
  g.lineWidth = 2.5;
  g.strokeStyle = P.hot;
  for (const n of store.S) {
    const r = rect(n);
    if (r.w > 3) ring(r);
  }
}

/** What is selected, in full: text on the canvas can be cut short, and cannot be copied. */
function details() {
  const n = store.S[0],
    e = store.edge;
  $('panel').hidden = !n && !e;
  if (n) {
    $('kind').textContent = labelOf(n.kind);
    $('name').textContent = n.name;
    $('desc').textContent = n.desc;
    $('code').textContent = n.code;
  } else if (e) {
    const [a, b] = store.D.ends(e).map((q) => q.name || labelOf(q.kind));
    $('kind').textContent = 'Arrow';
    $('name').textContent = e.label ?? '';
    $('desc').textContent = `From ${a} to ${b}`;
    $('code').textContent = '';
  }
  const links = n ? linksOf(store.D, n) : [];
  $('blinks').hidden = !links.length;
  $('blinks').textContent = countLinks(links);
  $('fly').hidden = !n || isLeaf(n.kind);
}

function showTree(on: boolean) {
  const fitted = isFitted();
  $('tree').hidden = !on;
  $('btree').setAttribute('aria-expanded', String(on));
  view.inset = on && view.W > 900 ? 276 : 0;
  if (on) {
    reveal(here());
    listTree();
  }
  if (fitted) look(frame(store.D.root));
  else view.draw();
}

// ---------- mouse, pen and touch ----------
const touches = new Map<number, [number, number]>();
let press: { x: number; y: number; moved: boolean } | null = null;
let tap: { t: number; x: number; y: number } | null = null;
/** The middle of the fingers, and how far apart they are. */
const grip = () => {
  const [a, b = a] = [...touches.values()];
  return { x: (a[0] + b[0]) / 2, y: (a[1] + b[1]) / 2, d: Math.hypot(a[0] - b[0], a[1] - b[1]) };
};
function clicked(x: number, y: number) {
  const n = hit(x, y),
    now = performance.now(),
    again = tap && now - tap.t < 380 && Math.hypot(x - tap.x, y - tap.y) < 24;
  tap = again ? null : { t: now, x, y };
  if (again && !isLeaf(n.kind)) {
    select([]);
    return flyTo(n);
  }
  const edge = !up(n) || openness(n) >= 0.5 ? hitEdge(x, y) : null;
  if (edge) select([], edge);
  else select(movable(n) && !isInk(n.kind) ? n : []);
}
canvas.addEventListener('pointerdown', (e) => {
  if (e.button > 1) return;
  if (e.button === 1) e.preventDefault();
  stop();
  toggle('find', false);
  canvas.focus({ preventScroll: true });
  canvas.setPointerCapture(e.pointerId);
  touches.set(e.pointerId, [e.clientX, e.clientY]);
  // A second finger makes it a pinch, never a click.
  press = { x: e.clientX, y: e.clientY, moved: touches.size > 1 || e.button === 1 };
});
canvas.addEventListener('pointermove', (e) => {
  if (!press || !touches.has(e.pointerId)) return;
  if (!press.moved && Math.hypot(e.clientX - press.x, e.clientY - press.y) < 4) return;
  press.moved = true;
  const was = grip();
  touches.set(e.pointerId, [e.clientX, e.clientY]);
  const now = grip();
  pan(now.x - was.x, now.y - was.y);
  if (was.d > 0 && now.d > 0) zoomAt(now.x, now.y, now.d / was.d);
  canvas.style.cursor = 'grabbing';
});
for (const type of ['pointerup', 'pointercancel'] as const)
  canvas.addEventListener(type, (e) => {
    if (!touches.delete(e.pointerId) || touches.size) return;
    canvas.style.cursor = '';
    if (type === 'pointerup' && press && !press.moved) clicked(e.clientX, e.clientY);
    press = null;
  });
canvas.addEventListener(
  'wheel',
  (e) => {
    e.preventDefault();
    wheel(e, e.clientX, e.clientY);
  },
  { passive: false },
);

// ---------- keyboard ----------
addEventListener('keydown', (e) => {
  const k = e.key.toLowerCase(),
    typing = e.target instanceof HTMLInputElement,
    n = store.S[0];
  if ((e.ctrlKey || e.metaKey) && k === 'k') {
    e.preventDefault();
    return openFind();
  }
  if (k === 'escape') {
    if (popOpen()) {
      toggle('find', false);
      canvas.focus();
    } else if (n || store.edge) select([]);
    else flyTo(up(here()) ?? store.D.root);
    return;
  }
  // Leave typing, buttons and the browser's own shortcuts alone.
  if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.target instanceof HTMLButtonElement && (k === 'enter' || k === ' ')) return;
  const step: Record<string, [number, number]> = {
    arrowleft: [70, 0],
    arrowright: [-70, 0],
    arrowup: [0, 70],
    arrowdown: [0, -70],
  };
  if (k === '/') {
    e.preventDefault();
    openFind();
  } else if (k === 'enter' && n && !isLeaf(n.kind)) {
    select([]);
    flyTo(n);
  } else if (k === '+' || k === '=') zoomBy(1.3);
  else if (k === '-') zoomBy(1 / 1.3);
  else if (k === '0') flyTo(store.D.root);
  else if (step[k] && e.target !== $('code')) {
    e.preventDefault();
    stop();
    pan(...step[k]);
  }
});

// ---------- buttons ----------
$('btree').onclick = () => showTree(!!$('tree').hidden);
// On a small screen the outline covers the diagram, so it makes way once something is picked.
$('rows').addEventListener('click', (e) => {
  if (view.W <= 900 && (e.target as Element).closest('.name')) showTree(false);
});
$('links').addEventListener('click', (e) => {
  if (view.W <= 900 && (e.target as Element).closest('button')) showTree(false);
});
$('blinks').onclick = () => showTree(true);
$('bfind').onclick = openFind;
$('btour').onclick = () => void tour();
$('q').oninput = search;
$('find').onsubmit = (e) => {
  e.preventDefault();
  $('hits').querySelector('button')?.click();
};
$('fly').onclick = () => {
  const n = store.S[0];
  select([]);
  flyTo(n);
};
$('zi').onclick = () => zoomBy(1.6);
$('zo').onclick = () => zoomBy(1 / 1.6);
$('home').onclick = () => flyTo(store.D.root);
$('theme').onclick = () =>
  setTheme(getComputedStyle(document.body).backgroundColor === 'rgb(23, 21, 19)' ? 'light' : 'dark');

// ---------- start ----------
const { icons, ...diagram } = JSON.parse($('diagram').textContent!) as DiagramData & { icons: typeof ICONS };
Object.assign(ICONS, icons);
store.readOnly = true;
const saved = prefs.get('zoom-theme');
if (saved) setTheme(saved);
readTheme();
measureWindow();
load(diagram);
forgetPlaces();
look(frame(store.D.root));
onChange(() => {
  details();
  listTree();
  view.draw();
});
startStage(marks, () => {
  readTheme();
  view.draw();
});
// For the tests and the console.
Object.assign(window, { __zoom: { id: (i: string) => store.D.byId.get(i), rect, render, store } });
document.documentElement.dataset.ready = '1';
