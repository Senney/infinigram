// The canvas in its window: drawing when something changed, and keeping up with size, colours and fonts.
import { crumbs } from './browse';
import { frame, isFitted, rebase, view } from './camera';
import { screen } from './geometry';
import { box, inWindow, paintScene, useCanvas } from './paint';
import type { Rect } from './routes';
import { store } from './store';
import { $ } from './util';

const canvas = $<HTMLCanvasElement>('c');
export const g = useCanvas(canvas);
export const context = canvas.getContext('2d')!;
/** How long the last frame took, and what to draw on top of the diagram. */
export const stage = { ms: 0, marks: () => {} };
const density = () => Math.min(devicePixelRatio || 1, 2);

/** An outline just outside a box. */
export function ring(r: Rect, m = 3) {
  box(g, r.x - m, r.y - m, r.w + 2 * m, r.h + 2 * m, Math.min(12, r.w * 0.2 + m), view);
  g.stroke();
}
export function render() {
  const t = performance.now(),
    scale = density();
  context.setTransform(scale, 0, 0, scale, 0, 0);
  screen.layout = paintScene(g, inWindow());
  stage.marks();
  stage.ms = performance.now() - t;
  crumbs();
}
let queued = 0;
view.draw = () => {
  queued ||= requestAnimationFrame(() => {
    queued = 0;
    render();
  });
};
export function measureWindow() {
  const r = canvas.getBoundingClientRect();
  view.W = r.width || 800;
  view.H = r.height || 600;
}

/** Starts drawing. A diagram has to be open by now. */
export function startStage(marks: () => void, themed: () => void) {
  stage.marks = marks;
  new ResizeObserver(() => {
    const fitted = isFitted();
    measureWindow();
    canvas.width = view.W * density();
    canvas.height = view.H * density();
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
}
