import { frames, motion } from '../lib/stubs';
import { extent, fly, frame, isFitted, look, pan, rebase, view, wheel, zoomAt } from '../../../src/camera';
import { here, rect } from '../../../src/geometry';
import type { Box, DiagramData } from '../../../src/model';
import { load, store } from '../../../src/store';
import type { Camera } from '../../../src/where';
import { Rng, clone, write } from '../lib/common';
import { sample } from '../lib/diagrams';
import { deep, far } from '../scene/diagrams';
import { boxes, random } from '../lib/gen';

const r = new Rng('camera');
const diagrams: Record<string, DiagramData> = { sample: sample(), deep: deep(), far: far() };
for (let i = 0; i < 4; i++) diagrams['r' + i] = random(r, { depth: 3, most: 5 });

const cam = (c: Camera) => [c.f.id, c.x, c.y, c.k];
const id = (i: string) => store.D.byId.get(i) as Box;
const size = () => {
  const [W, H] = r.pick([
    [1280, 800],
    [1280, 800],
    [1920, 1080],
    [420, 740],
    [300, 200],
    [801, 603],
  ]);
  Object.assign(view, { W, H, inset: r.chance(0.3) && W > 900 ? 236 : 0, foot: r.chance(0.15) ? 90 : 0 });
  return { W, H, inset: view.inset, foot: view.foot };
};
const open = (name: string) => {
  load(clone(diagrams[name]));
  view.cam = frame(store.D.root);
  rebase();
};

const cases: unknown[] = [];
const names = Object.keys(diagrams);
for (let i = 0; i < 80; i++) {
  const name = i < 30 ? 'sample' : i < 40 ? 'deep' : r.pick(names),
    win = size();
  open(name);
  const all = boxes(store.D.root);
  const start = cam(view.cam);
  const moves: unknown[] = [];
  let aim: Box | undefined;
  for (let k = r.int(8, 40); k > 0; k--) {
    const what = r.pick(['zoom', 'zoom', 'zoom', 'zoom', 'pan', 'pan', 'wheel', 'wheel', 'look', 'frame']);
    /** Mostly at a box inside the one in view, and at the same one for a while, so that the camera goes into it. */
    const at = (): [number, number] => {
      const kids = here().kids;
      if (kids.length && r.chance(0.75)) {
        if (!aim || !kids.includes(aim) || r.chance(0.1)) aim = r.pick(kids);
        const q = rect(aim);
        return [q.x + q.w / 2, q.y + q.h / 2];
      }
      return [r.num(0, view.W), r.num(0, view.H)];
    };
    let move: Record<string, unknown>;
    if (what === 'zoom') {
      const [px, py] = at(),
        z = r.chance(0.2) ? r.num(0.02, 40) : r.chance(0.6) ? r.num(1.05, 2.2) : r.num(0.45, 0.95);
      zoomAt(px, py, z);
      move = { do: 'zoomAt', px, py, z };
    } else if (what === 'pan') {
      const dx = r.num(-600, 600),
        dy = r.num(-500, 500);
      pan(dx, dy);
      move = { do: 'pan', dx, dy };
    } else if (what === 'wheel') {
      const e = {
        deltaMode: r.pick([0, 0, 0, 1, 2]),
        deltaX: r.pick([0, 0, r.int(-120, 120)]),
        deltaY: r.pick([r.int(-400, 400), r.int(-60, 60), 0]),
        ctrlKey: r.chance(0.2),
        metaKey: r.chance(0.05),
        shiftKey: r.chance(0.1),
      };
      const [x, y] = at(),
        pans = r.chance(0.3);
      wheel(e as WheelEvent, x, y, pans);
      move = { do: 'wheel', e, x, y, pans };
    } else if (what === 'look') {
      const n = r.pick(all),
        c = { f: id(n.id), x: r.num(-200, 1200), y: r.num(-200, 900), k: Math.exp(r.num(-3, 4)) };
      move = { do: 'look', to: cam(c) };
      look(c);
    } else {
      const n = r.pick(all);
      look(frame(id(n.id)));
      move = { do: 'go', box: n.id };
    }
    moves.push({ ...move, cam: cam(view.cam), here: here().id, fitted: isFitted() });
  }
  cases.push({ name: `${i}-${name}`, diagram: name, ...win, start, moves });
}

const frameCases: unknown[] = [];
for (const name of names) {
  for (let i = 0; i < 3; i++) {
    const win = size();
    open(name);
    const all = boxes(store.D.root);
    frameCases.push({
      name: `${name}-${i}`,
      diagram: name,
      ...win,
      extentRoot: extent(store.D.root),
      frames: (name === 'deep' ? all : r.some(all, 25)).map((n) => [n.id, ...cam(frame(id(n.id)))]),
    });
  }
}

// ---------- flying ----------
const settle = () => new Promise((ok) => setTimeout(ok, 0));
const flights: unknown[] = [];
async function flight(name: string, from: string, to: string, step: number, win = size(), calm = false) {
  Object.assign(view, win);
  open(name);
  look(frame(id(from)));
  const start = cam(view.cam);
  motion.matches = calm;
  let arrived: boolean | null = null;
  void fly(id(to)).then((v) => (arrived = v));
  const ticks: unknown[] = [];
  for (let t = 1000; ; t += step) {
    await settle();
    const f = frames.shift();
    if (!f) break;
    f(t);
    ticks.push([t, ...cam(view.cam)]);
    if (ticks.length > 4000) throw new Error('A flight did not end.');
  }
  await settle();
  motion.matches = false;
  flights.push({
    name: `${flights.length}-${name}-${from}-${to}${calm ? '-calm' : ''}`,
    diagram: name,
    ...win,
    from,
    to,
    start,
    calm,
    ticks,
    end: cam(view.cam),
    arrived,
  });
}
const usual = { W: 1280, H: 800, inset: 0, foot: 0 };
await flight('sample', 'root', 'OrderService', 40, usual);
await flight('sample', 'root', 'orders', 16.7, usual);
await flight('sample', 'OrderService', 'root', 40, usual);
await flight('sample', 'OrderService', 't_orders', 40, usual);
await flight('sample', 't_orders', 'status', 50, usual);
await flight('sample', 'orders', 'orders', 50, usual);
await flight('sample', 'web', 'mobile', 50, usual);
await flight('sample', 'root', 's21', 60, usual);
await flight('sample', 'root', 'checkout', 40, usual, true);
await flight('deep', 'root', 'd120', 90, usual);
await flight('deep', 'd120', 'root', 90, usual);
await flight('deep', 'd60', 'side59', 70, usual);
await flight('deep', 'd3', 'd9', 45, usual);
await flight('far', 'root', 'f3', 60, usual);
await flight('far', 'f1', 'f4', 60, usual);
for (let i = 0; i < 20; i++) {
  const name = r.pick(names.filter((n) => n !== 'deep')),
    all = boxes(diagrams[name].root);
  await flight(name, r.pick(all).id, r.pick(all).id, r.pick([33, 50, 80]));
}
// The first tick of each hop is where it starts, and one past the end is where it stops: shown with uneven steps.
await flight('sample', 'root', 'status', 911, usual);
write('camera.json', { diagrams, frames: frameCases, flights }, cases);
