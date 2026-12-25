// A page that holds the real drawing code, so that it can be asked for more than the app shows from outside.
import '../../../../src/fonts.css';
import '../../../../src/style.css';
import type { Seen } from '../../../../src/arrows';
import { dots, grab } from '../../../../src/bend';
import { forget, frame, look as lookFrom, pan, rebase, view, zoomAt } from '../../../../src/camera';
import { handles, here, hit, hitEdge, movable, rect, room, screen, showsHandles } from '../../../../src/geometry';
import { isRow } from '../../../../src/kinds';
import type { Box, DiagramData } from '../../../../src/model';
import { MONO, SANS, forgetPictures, inWindow, measure, paintScene, useCanvas } from '../../../../src/paint';
import type { Mark } from '../../../../src/propose';
import { load, store } from '../../../../src/store';
import { SvgSurface } from '../../../../src/svg';
import { readTheme, setTheme } from '../../../../src/theme';
import type { Spec, Step } from '../specs';

view.draw = () => {};
useCanvas(document.getElementById('c') as HTMLCanvasElement);
const ruler = document.createElement('canvas').getContext('2d')!;
const byId = (id: string) => {
  const n = store.D.byId.get(id);
  if (!n) throw new Error('A view names a box that is not there: ' + id);
  return n;
};

function step(s: Step) {
  if ('go' in s) return lookFrom(frame(byId(s.go)));
  if ('zoomAt' in s) return zoomAt(...s.zoomAt);
  if ('pan' in s) return pan(...s.pan);
  const [id, v] = 'zoomBox' in s ? s.zoomBox : s.openBox;
  const n = byId(id);
  let r = rect(n);
  if ('zoomBox' in s) return zoomAt(r.x + r.w / 2, r.y + r.h / 2, v);
  // Bring the box to the middle, then zoom until the measure that opens it is v.
  pan(view.W / 2 - r.x - r.w / 2, view.H / 2 - r.y - r.h / 2);
  r = rect(n);
  const m = n.kind === 'table' || n.kind === 'class' ? r.w : isRow(n.kind) ? r.h * 2.1 : Math.min(r.w, r.h * 1.5);
  zoomAt(view.W / 2, view.H / 2, v / m);
}

const cam = () => ({ box: view.cam.f.id, x: view.cam.x, y: view.cam.y, k: view.cam.k });

function svg() {
  const s = new SvgSurface(Math.round(view.W), Math.round(view.H), ruler);
  // Kept, as the app keeps it, for clicks, dots and the list of what was drawn.
  screen.layout = paintScene(s, inWindow());
  return s.toString('');
}

/** The boxes that the last drawing went through, in the order it did. */
function visible() {
  const { top, shown } = screen.layout!;
  const out: [string, number, number, number, number, number][] = [];
  const walk = ({ n, r, open, kids }: Seen) => {
    out.push([n.id, r.x, r.y, r.w, r.h, open]);
    kids.forEach(walk);
  };
  walk(top);
  if (out.length !== shown) throw new Error(`${out.length} boxes listed but ${shown} drawn`);
  return { start: top.n.id, boxes: out };
}

/** The diagram comes as text, because Playwright cannot pass one that goes 120 levels deep. */
async function draw(spec: Spec, data: string) {
  setTheme(spec.theme ?? 'light');
  readTheme();
  forgetPictures();
  load(JSON.parse(data) as DiagramData);
  store.readOnly = !!spec.readOnly;
  Object.assign(view, { W: spec.W ?? 1280, H: spec.H ?? 800, inset: spec.inset ?? 0, foot: 0 });
  view.cam = frame(store.D.root);
  rebase();
  spec.steps?.forEach(step);
  store.marks = spec.marks ? new Map(spec.marks as [string, Mark][]) : null;
  store.S = (spec.selected ?? []).map(byId);
  store.edge = spec.edge ? store.D.edgeById.get(spec.edge)! : null;
  if (spec.edge && !store.edge) throw new Error('A view names an arrow that is not there: ' + spec.edge);
  forget();
  let text = svg();
  let pictures: Record<string, [number, number]> | undefined;
  if (Object.keys(store.D.assets).length) {
    // Pictures load after the first time they are asked for.
    await new Promise((r) => setTimeout(r, 250));
    text = svg();
    // The drawing places a picture by the size the browser gives it, in whole pixels.
    pictures = {};
    for (const [id, a] of Object.entries(store.D.assets)) {
      const i = new Image();
      i.src = a.src;
      await i.decode();
      pictures[id] = [i.naturalWidth, i.naturalHeight];
    }
  }
  const { start, boxes } = visible(),
    { shown, paths: found } = screen.layout!;
  const paths: unknown[] = [];
  if (!spec.brief)
    for (const e of store.D.edges) {
      const p = found.get(e);
      if (p)
        paths.push([
          e.id,
          p.pts,
          p.spot ? [p.spot.x, p.spot.y, p.spot.w, p.spot.h, (p.spot as { up?: boolean }).up ? 1 : 0] : null,
        ]);
    }
  const one = store.S.length === 1 && movable(store.S[0]) ? store.S[0] : null;
  return {
    camera: cam(),
    start,
    shown,
    here: here().id,
    svg: text,
    boxes,
    paths,
    dots: store.edge ? dots(store.edge) : null,
    handles: one && showsHandles(one) ? handles(one) : null,
    ...(pictures ? { pictures } : {}),
  };
}

/** For the view drawn last. */
function probe(points: [number, number][]) {
  return points.map(([x, y]) => {
    const h = hit(x, y);
    return {
      p: [x, y],
      hit: h.id,
      room: room(x, y).id,
      edge: hitEdge(x, y)?.id ?? null,
      movable: movable(h),
      ...(store.edge ? { grab: grab(x, y, 10) } : {}),
    };
  });
}
const segments = () => screen.layout!.hits.map(([e, p, q]) => [e.id, p, q]);
/** Where the two ends of each arrow are taken to be, seen from the box that holds both. */
const anchors = () =>
  store.D.edges.map((e) => {
    const [a, b] = store.D.ends(e),
      top = store.D.shared(a, b);
    const { where } = screen.layout!;
    return a === top || b === top ? [e.id, null] : [e.id, top.id, where.anchor(a, top), where.anchor(b, top)];
  });

const FACES: [string, number][] = [
  [SANS, 400],
  [SANS, 500],
  [SANS, 700],
  [MONO, 400],
  [MONO, 600],
];
function widths(strings: string[], sizes: number[]) {
  return {
    faces: FACES.map(([family, weight]) => ({ family, weight })),
    rows: strings.map((s) => ({
      s,
      w: FACES.map(([family, weight]) =>
        sizes.map((px) => {
          ruler.font = `${weight} ${px.toFixed(1)}px ${family}`;
          return ruler.measureText(s).width;
        }),
      ),
      measure: measure(s, 100),
    })),
  };
}

async function ready() {
  const faces = [
    '400 16px "Schibsted Grotesk"',
    '500 16px "Schibsted Grotesk"',
    '700 16px "Schibsted Grotesk"',
    '400 16px "JetBrains Mono"',
    '600 16px "JetBrains Mono"',
  ];
  for (const f of faces) if (!(await document.fonts.load(f)).length) throw new Error('A font did not load: ' + f);
  await document.fonts.ready;
}

const ref = { draw, probe, segments, anchors, widths };
declare global {
  interface Window {
    ref: typeof ref;
  }
}
void ready().then(() => {
  window.ref = ref;
});
