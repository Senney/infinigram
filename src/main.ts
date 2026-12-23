import './style.css';
import { fly, frame, isFitted, look as lookFrom, rebase, stop, view, zoomAt } from './camera';
import * as edit from './edit';
import { canLink, handles, hit, movable, rect, showsHandles } from './geometry';
import { initFiles } from './files';
import { initKeys } from './keys';
import type { Box, DiagramData } from './model';
import { box, paintScene, shown, toSvg, useCanvas } from './paint';
import { crumbs, initPanels, refresh, setTool, showSide, swatches } from './panels';
import { initPointer, pointer } from './pointer';
import type { Rect } from './routes';
import { change, load, onChange, redo, select, store, undo } from './store';
import { stress } from './stress';
import { initLink } from './link';
import { initReview } from './review';
import { P, look, readTheme, setTheme } from './theme';
import { $, prefs } from './util';

const canvas = $<HTMLCanvasElement>('c');
const g = useCanvas(canvas);
const real = canvas.getContext('2d')!;
let queued = 0,
  ms = 0;

function ring(r: Rect, m = 3) {
  box(g, r.x - m, r.y - m, r.w + 2 * m, r.h + 2 * m, Math.min(12, r.w * 0.2 + m));
  g.stroke();
}
/** Selection, handles and whatever is being dragged. */
function marks() {
  const { S } = store,
    d = pointer.drag,
    one = S.length === 1 && movable(S[0]) ? S[0] : null;
  g.lineWidth = 2.5;
  g.strokeStyle = g.fillStyle = P.hot;
  for (const n of S) {
    const r = rect(n);
    if (r.w > 3) ring(r);
  }
  if (one && one.kind !== 'ink') {
    const r = rect(one);
    if (r.w > 24) g.fillRect(r.x + r.w - 4, r.y + r.h - 4, 11, 11);
  }
  if (one && !d && showsHandles(one))
    for (const [x, y] of handles(one)) {
      g.beginPath();
      g.ellipse(x, y, 5, 5, 0, 0, 2 * Math.PI);
      g.fill();
    }
  if (!d) return;
  if (d.box) {
    g.lineWidth = 2;
    g.setLineDash([7, 5]);
    real.strokeRect(d.box.x, d.box.y, d.box.w, d.box.h);
    g.setLineDash([]);
  }
  if (d.pts) {
    g.strokeStyle = look(d.p!).ink;
    g.lineWidth = 2.5;
    g.lineCap = g.lineJoin = 'round';
    g.beginPath();
    d.pts.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p)));
    g.stroke();
  }
  if (d.mode === 'link') {
    const r = rect(d.n),
      o = hit(d.px, d.py);
    g.beginPath();
    g.moveTo(r.x + r.w / 2, r.y + r.h / 2);
    g.lineTo(d.px, d.py);
    g.stroke();
    ring(r);
    if (canLink(d.n, o)) ring(rect(o));
  }
  if (d.guides) {
    g.lineWidth = 1;
    for (const [a, b, c, e] of d.guides) {
      g.beginPath();
      g.moveTo(a, b);
      g.lineTo(c, e);
      g.stroke();
    }
  }
  if (d.into) {
    g.lineWidth = 3;
    ring(rect(d.into), -4);
  }
}
function render() {
  const t = performance.now(),
    scale = Math.min(devicePixelRatio || 1, 2);
  real.setTransform(scale, 0, 0, scale, 0, 0);
  paintScene(g);
  marks();
  ms = performance.now() - t;
  crumbs();
}
view.draw = () => {
  queued ||= requestAnimationFrame(() => {
    queued = 0;
    render();
  });
};

onChange((what) => {
  const { D } = store,
    c = view.cam;
  if (what === 'load') view.cam = frame(D.root);
  else if (what === 'edit' && D.byId.get(c.f.id) !== c.f) view.cam = frame(D.byId.get(c.f.id) ?? D.root); // the box we were in is gone, or is a new copy
  if (what !== 'select') rebase();
  view.draw();
});

function themed() {
  readTheme();
  swatches();
  refresh();
  view.draw();
}

async function boot() {
  const saved = prefs.get('zoom-theme') ?? '',
    themes = $<HTMLSelectElement>('mtheme');
  if (saved) setTheme(saved);
  themes.value = saved;
  themes.onchange = () => setTheme(themes.value);
  readTheme();
  initPanels();
  initPointer();
  initKeys();
  initReview();
  $('undo').onclick = undo;
  $('redo').onclick = redo;
  $('zi').onclick = () => zoomAt(view.W / 2, view.H / 2, 1.6);
  $('zo').onclick = () => zoomAt(view.W / 2, view.H / 2, 1 / 1.6);
  setTool('v');
  const r = canvas.getBoundingClientRect();
  view.W = r.width || 800;
  view.H = r.height || 600;
  await initFiles();
  initLink();
  themed();
  if (view.W > 1100) showSide('lib');
  new ResizeObserver(() => {
    const r = canvas.getBoundingClientRect(),
      fitted = isFitted(),
      d = Math.min(devicePixelRatio || 1, 2);
    view.W = r.width || 800;
    view.H = r.height || 600;
    canvas.width = view.W * d;
    canvas.height = view.H * d;
    if (view.W <= 900) view.inset = 0;
    if (fitted) view.cam = frame(store.D.root);
    rebase();
    render();
  }).observe(canvas);
  new MutationObserver(themed).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  matchMedia('(prefers-color-scheme:dark)').addEventListener('change', themed);
  for (const f of [
    '400 16px "Schibsted Grotesk"',
    '500 16px "Schibsted Grotesk"',
    '700 16px "Schibsted Grotesk"',
    '400 16px "JetBrains Mono"',
    '600 16px "JetBrains Mono"',
  ])
    document.fonts.load(f).then(view.draw, () => {});
  document.documentElement.dataset.ready = '1';
}

// For the tests and the console.
declare global {
  interface Window {
    __zoom: object;
  }
}
window.__zoom = {
  get cam() {
    return view.cam;
  },
  get D() {
    return store.D;
  },
  get S() {
    return store.S;
  },
  get edge() {
    return store.edge;
  },
  get stats() {
    return { ms, shown };
  },
  id: (i: string) => store.D.byId.get(i),
  rect,
  fly,
  frame,
  render,
  select,
  change,
  undo,
  redo,
  edit,
  stress,
  svg: () => toSvg(''),
  load: (d: DiagramData) => {
    load(d);
    render();
  },
  go(i: string) {
    stop();
    lookFrom(frame(store.D.byId.get(i) as Box));
    render();
  },
};
void boot();
