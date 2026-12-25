// What the tests in test/ are asked while they run, and the files written from it. See instrument.mjs.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import type { Page } from 'playwright';
import { Diagram, type DiagramData } from '../../../src/model';
import { OUT, flat, json, write } from '../lib/common';

/* eslint-disable @typescript-eslint/no-explicit-any */
delete process.env.UPDATE; // nothing in test/ is ever written
const G = globalThis as any;
G.__app = process.argv[3];

export interface State {
  camera: { box: string; x: number; y: number; k: number };
  W: number;
  H: number;
  inset: number;
  theme: string;
  selected: string[];
  edge: string | null;
  marks: [string, string][] | null;
  diagram: string;
}
type Watched = Page & { raw: Page['evaluate']; seen?: Seen[] };
interface Seen {
  overlay: string;
  ops: unknown[];
  before: string;
  after: string;
  names: [string, string][];
  W: number;
  H: number;
  origin: [number, number];
}

/** The state at the time each SVG was taken. */
export const drawn = new Map<string, State>();
const gestures = new Map<string, Seen[]>();

G.__watch = (p: Watched) => {
  const raw = (p.raw = p.evaluate.bind(p) as Page['evaluate']);
  // looks.mjs allows 150 ms for a new window size to be taken in. With all this running beside it, wait until it is.
  const resize = p.setViewportSize.bind(p);
  p.setViewportSize = async (size) => {
    await resize(size);
    await raw(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
  };
  p.evaluate = (async (f: any, a: any) => {
    const r: any = await raw(f, a);
    if (typeof r === 'string' && r.startsWith('<svg')) drawn.set(r, await raw(() => (window as any).__last));
    // The state that gestures.mjs writes down after a step.
    else if (p.seen && Array.isArray(r) && String(r[0]).startsWith('selected '))
      p.seen.push(
        await raw(() => {
          const w = window as any,
            c = document.getElementById('c')!.getBoundingClientRect(),
            { W, H } = w.__state();
          return {
            overlay: w.__overlay(),
            ops: w.__ops,
            before: w.start,
            after: JSON.stringify(w.__zoom.D),
            names: [...w.began.ids],
            W,
            H,
            origin: [c.x, c.y] as [number, number],
          };
        }),
      );
    return r;
  }) as Page['evaluate'];
};
G.__case = async (p: Watched, name: string, f: () => Promise<unknown>) => {
  if (G.__gestures) {
    p.seen = [];
    await p.raw(() => void ((window as any).__ops = []));
  }
  await f();
  if (p.seen?.length) gestures.set(name, p.seen);
};

// ---------- writing ----------
export const views: ({ name: string } & Partial<State> & { overlay?: string })[] = [];

const corpus = 'test/corpus';
const known = new Map(
  readdirSync(corpus)
    .filter((f) => f.endsWith('.izd'))
    .map((f) => {
      const data = JSON.parse(readFileSync(path.join(corpus, f), 'utf8')) as DiagramData;
      return [JSON.stringify(new Diagram(data)), `${corpus}/${f}`];
    }),
);
/** Views by name. A diagram that is not one of the corpus is written beside them, once. */
function writeViews(topic: string, marked: boolean) {
  views.sort((a, b) => (a.name < b.name ? -1 : 1));
  mkdirSync(path.join(OUT, 'tests/diagrams'), { recursive: true });
  const cases = views.map(({ name, diagram, selected, edge, marks, ...v }) => {
    let at = known.get(diagram!);
    if (!at) {
      known.set(diagram!, (at = `tests/diagrams/${name.replaceAll('/', '-')}.json`));
      writeFileSync(path.join(OUT, at), diagram + '\n');
    }
    return { name, diagram: at, ...v, ...(marked ? { selected, edge } : {}), marks };
  });
  write(`tests/${topic}.json`, {}, cases);
}

function writeGestures() {
  const { GESTURES, diagram } = G.__gestures as { GESTURES: Record<string, unknown[]>; diagram: DiagramData };
  let size: object | undefined;
  const cases = Object.entries(GESTURES).map(([name, steps]) => {
    const seen = gestures.get(name);
    if (!seen) throw new Error('A gesture was not seen: ' + name);
    const last = seen[seen.length - 1],
      names = new Map(last.names);
    size ??= { W: last.W, H: last.H, origin: last.origin };
    const was = flat(JSON.parse(last.before)),
      now = flat(JSON.parse(last.after)),
      changed = Object.fromEntries(Object.entries(now).filter(([k, v]) => json(v) !== json(was[k])));
    // New things are called new1, new2, as in test/looks/gestures.json.
    return JSON.parse(
      json({
        name,
        steps,
        overlays: seen.map((s) => s.overlay),
        ops: last.ops,
        changed,
        removed: Object.keys(was).filter((k) => !now[k]),
      }).replace(/made\d+/g, (id) => names.get(id) ?? id),
    );
  });
  write('tests/gestures.json', { ...size, camera: { box: 'root', x: 640, y: 400, k: 1 }, diagram }, cases);
}

export async function done(topic: string) {
  if (topic === 'gestures') writeGestures();
  else writeViews(topic, topic === 'pictures');
  process.exit(0);
}
