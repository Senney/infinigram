import './fonts.css';
import './style.css';
import { dots } from './bend';
import { fly, frame, look as lookFrom, rebase, stop, view, zoomAt } from './camera';
import * as edit from './edit';
import { canLink, handles, hit, hitEdge, movable, rect, screen, showsHandles } from './geometry';
import { initFiles } from './files';
import { initKeys } from './keys';
import { isInk } from './kinds';
import type { Box, DiagramData } from './model';
import { pictureOf, toSvg } from './paint';
import { initPanels, refresh, setTool, showSide, swatches } from './panels';
import { initPointer, pointer } from './pointer';
import { change, load, onChange, redo, select, store, undo } from './store';
import { context, g, measureWindow, render, ring, stage, startStage } from './stage';
import { stress } from './stress';
import { initLink } from './link';
import type { Edit } from './propose';
import { initReview, pending, suggest } from './review';
import { initUpdate } from './update';
import { P, look, readTheme, setTheme } from './theme';
import { $, prefs } from './util';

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
  if (one && !isInk(one.kind)) {
    const r = rect(one);
    if (r.w > 24) g.fillRect(r.x + r.w - 4, r.y + r.h - 4, 11, 11);
  }
  if (one && !d && showsHandles(one))
    for (const [x, y] of handles(one)) {
      g.beginPath();
      g.ellipse(x, y, 5, 5, 0, 0, 2 * Math.PI);
      g.fill();
    }
  if (store.edge && (!d || !d.moved || d.mode === 'bend' || d.mode === 'pan'))
    for (const { at, solid } of dots(store.edge)) {
      g.beginPath();
      g.ellipse(...at, solid ? 6 : 4.5, solid ? 6 : 4.5, 0, 0, 2 * Math.PI);
      g.lineWidth = solid ? 2 : 1.75;
      g.fillStyle = solid ? P.hot : P.white;
      g.strokeStyle = solid ? P.white : P.hot;
      g.fill();
      g.stroke();
    }
  g.strokeStyle = g.fillStyle = P.hot;
  if (!d) return;
  if (d.box) {
    g.lineWidth = 2;
    g.setLineDash([7, 5]);
    context.strokeRect(d.box.x, d.box.y, d.box.w, d.box.h);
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
  measureWindow();
  await initFiles();
  initLink();
  initUpdate();
  themed();
  if (view.W > 1100) showSide('lib');
  startStage(marks, themed);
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
    return { ms: stage.ms, shown: screen.layout?.shown ?? 0 };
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
  dots,
  edit,
  stress,
  look: lookFrom,
  at: (x: number, y: number) => ({ box: hit(x, y).id, edge: hitEdge(x, y)?.id }),
  suggest: (edits: Edit[]) => suggest(edits, 'To test', 'A test'),
  picture: (i: string) => pictureOf(pending()?.D ?? store.D, store.D.byId.get(i)!, pending()?.marks ?? null),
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
