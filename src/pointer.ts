// Mouse, pen and touch on the canvas: which gesture a press starts, and clicks. What each one does is in gestures.ts.
import { grab } from './bend';
import { toggle } from './browse';
import { fly, pan, stop, view, wheel, zoomAt } from './camera';
import { roots } from './edit';
import { handles, here, hit, hitEdge, movable, openness, rect, showsHandles } from './geometry';
import {
  drawing,
  framing,
  inking,
  linking,
  moving,
  panning,
  resizing,
  steering,
  writing,
  type Gesture,
} from './gestures';
import { isInk, isLeaf } from './kinds';
import { closeEdit, contextMenu, rename, setTool, ui, type Tool } from './panels';
import { select, store, up } from './store';
import { $ } from './util';

/** A press on the canvas that has not ended yet. */
interface Drag {
  gesture: Gesture;
  /** Where it started. */
  x: number;
  y: number;
  shift: boolean;
  moved: boolean;
}
export const pointer = { drag: null as Drag | null, at: [400, 300] as [number, number], space: false };

const canvas = $<HTMLCanvasElement>('c');
const touches = new Map<number, [number, number]>();
let pinch: { d: number; x: number; y: number } | null = null;
let tap: { t: number; x: number; y: number } | null = null;
const at = (e: MouseEvent): [number, number] => {
  const r = canvas.getBoundingClientRect();
  return [e.clientX - r.left, e.clientY - r.top];
};
const single = () => (store.S.length === 1 && movable(store.S[0]) ? store.S[0] : null);
const onHandle = (x: number, y: number, near: number) => {
  const n = single();
  return n && showsHandles(n) && handles(n).some(([a, b]) => Math.hypot(a - x, b - y) < near) ? n : null;
};

/** What a press with each tool starts. With the pointer, it depends on what is there. */
const START: Record<Tool, (x: number, y: number, e: PointerEvent) => Gesture> = {
  b: drawing,
  p: inking,
  t: writing,
  a(x, y) {
    const n = hit(x, y);
    return up(n) ? linking(x, y, n) : panning(x, y);
  },
  v(x, y, e) {
    const touch = e.pointerType === 'touch',
      near = touch ? 24 : 13,
      n = hit(x, y),
      one = single(),
      r = one && rect(one),
      from = onHandle(x, y, near),
      dot = grab(x, y, touch ? 24 : 10);
    if (dot && store.edge) return steering(x, y, store.edge, dot);
    if (one && r && !isInk(one.kind) && Math.hypot(r.x + r.w - x, r.y + r.h - y) < near) return resizing(x, y, one);
    if (from) return linking(x, y, from);
    if (e.shiftKey) return framing(x, y);
    if (store.S.some((s) => store.D.inside(n, s) && movable(s))) return moving(x, y, roots());
    // A closed box moves straight away. An open one pans until it is selected.
    if (up(n) && openness(n) < 0.5 && movable(n) && !hitEdge(x, y)) return moving(x, y, [n], n);
    return panning(x, y);
  },
};

function down(e: PointerEvent) {
  if (e.button > 1) return;
  stop();
  toggle('menu', false);
  canvas.focus({ preventScroll: true });
  canvas.setPointerCapture(e.pointerId);
  const [x, y] = at(e);
  touches.set(e.pointerId, [x, y]);
  if (touches.size === 2) {
    finish(true);
    const [a, b] = [...touches.values()];
    pinch = { d: Math.hypot(a[0] - b[0], a[1] - b[1]), x: (a[0] + b[0]) / 2, y: (a[1] + b[1]) / 2 };
    return;
  }
  if (e.button === 1) e.preventDefault();
  const looking = e.button === 1 || pointer.space || store.truth, // suggested changes can only be looked at
    gesture = (looking ? panning : START[ui.tool])(x, y, e);
  pointer.drag = { gesture, x, y, shift: e.shiftKey, moved: false };
}

function move(e: PointerEvent) {
  const [x, y] = at(e);
  pointer.at = [x, y];
  if (!touches.has(e.pointerId)) {
    if (ui.tool === 'v')
      canvas.style.cursor = pointer.space
        ? 'grab'
        : onHandle(x, y, 13)
          ? 'crosshair'
          : grab(x, y, 10)
            ? 'move'
            : 'default';
    return;
  }
  touches.set(e.pointerId, [x, y]);
  if (pinch && touches.size >= 2) {
    const [a, b] = [...touches.values()],
      d = Math.hypot(a[0] - b[0], a[1] - b[1]),
      mx = (a[0] + b[0]) / 2,
      my = (a[1] + b[1]) / 2;
    pan(mx - pinch.x, my - pinch.y);
    if (pinch.d > 0 && d > 0) zoomAt(mx, my, d / pinch.d);
    pinch = { d, x: mx, y: my };
    return;
  }
  const d = pointer.drag;
  if (!d || (!d.moved && Math.hypot(x - d.x, y - d.y) < 4)) return;
  d.moved = true;
  const all = e.getCoalescedEvents?.() ?? [];
  d.gesture.move({ x, y, all: (all.length ? all : [e]).map(at), shift: e.shiftKey, alt: e.altKey });
  if (d.gesture.cursor) canvas.style.cursor = d.gesture.cursor;
  view.draw();
}

function finish(cancel: boolean) {
  const d = pointer.drag;
  pointer.drag = null;
  setTool(ui.tool);
  view.draw();
  if (!d) return;
  const { gesture, x, y, shift, moved } = d;
  if (moved) return cancel ? gesture.cancel?.() : gesture.drop?.();
  if (cancel) return;
  const again = () => doubled(x, y);
  if (gesture.click) gesture.click(again);
  else if (ui.tool === 'v' || store.truth) clicked(x, y, shift, again());
}
/** Whether a click here follows another one closely enough to make a double-click. */
function doubled(x: number, y: number) {
  const now = performance.now(),
    yes = !!tap && now - tap.t < 380 && Math.hypot(x - tap.x, y - tap.y) < 24;
  tap = yes ? null : { t: now, x, y };
  return yes;
}
function clicked(x: number, y: number, shift: boolean, again: boolean) {
  const n = hit(x, y),
    edge = n === store.D.root || openness(n) >= 0.5 ? hitEdge(x, y) : null;
  if (again && isLeaf(n.kind)) {
    if (store.truth) return;
    select(n);
    rename(n);
  } else if (again) {
    select([]);
    void fly(n);
  } else if (shift && up(n)) select(store.S.includes(n) ? store.S.filter((q) => q !== n) : [...store.S, n]);
  else if (edge) select([], edge);
  else select(movable(n) ? n : []);
}

export function initPointer() {
  canvas.addEventListener('pointerdown', down);
  canvas.addEventListener('pointermove', move);
  canvas.addEventListener('pointerup', (e) => {
    touches.delete(e.pointerId);
    if (pinch) {
      if (touches.size < 2) {
        pinch = null;
        touches.clear();
      }
      return;
    }
    finish(false);
  });
  canvas.addEventListener('pointercancel', (e) => {
    touches.delete(e.pointerId);
    pinch = null;
    finish(true);
  });
  canvas.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    closeEdit(true);
    stop();
    const [x, y] = at(e),
      n = hit(x, y),
      dot = grab(x, y, 10),
      edge = dot ? store.edge : openness(n) >= 0.5 ? hitEdge(x, y) : null;
    if (edge) select([], edge);
    else if (!store.S.some((s) => store.D.inside(n, s))) select(n !== here() && movable(n) ? n : []);
    contextMenu(e.clientX, e.clientY, edge ? grab(x, y, 10) : null);
  });
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      closeEdit(true);
      toggle('ctx', false);
      wheel(e, ...at(e), ui.wheelPans);
    },
    { passive: false },
  );
}
