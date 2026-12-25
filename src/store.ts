// The open diagram, what is selected, and the undo history. Other modules listen for changes with onChange.
import { Diagram, type Box, type DiagramData, type Edge, type Op } from './model';
import type { Mark } from './propose';

interface Step {
  tag?: string;
  ops: Op[];
}

export const store = {
  /** The diagram on screen. While suggested changes are shown, this is a copy with those changes in it. */
  D: null as unknown as Diagram,
  /** The person's own diagram, set only while suggested changes are shown. Nothing can be edited meanwhile. */
  truth: null as Diagram | null,
  /** What the suggested changes do, by box or arrow id, while they are shown. */
  marks: null as ReadonlyMap<string, Mark> | null,
  /** Selected boxes. */
  S: [] as Box[],
  /** Selected arrow. */
  edge: null as Edge | null,
  past: [] as Step[],
  future: [] as Step[],
  /** This is an exported page: the diagram can only be looked at. */
  readOnly: false,
  /** There are changes that are not in a file yet. */
  dirty: false,
};

/** The person's own diagram, whatever is on screen. */
export const real = () => store.truth ?? store.D;
/** Called when someone tries to edit while suggested changes are shown. */
export const guard = { blocked: () => {} };

/** 'swap' means suggested changes were shown or hidden: the diagram itself did not change. */
type Listener = (what: 'load' | 'edit' | 'select' | 'swap') => void;
const listeners: Listener[] = [];
export const onChange = (f: Listener) => listeners.push(f);
const tell: Listener = (what) => listeners.forEach((f) => f(what));

export const up = (n: Box) => store.D.up(n);
export const isRoot = (n: Box) => n === store.D.root;

function after() {
  const { D } = store;
  store.S = store.S.filter((n) => D.byId.get(n.id) === n);
  if (store.edge && !D.edgeById.has(store.edge.id)) store.edge = null;
  store.dirty = true;
  tell('edit');
}

/** Makes a change that can be undone. Edits that share a tag (typing in one field) undo as one step. */
export function change(ops: Op[], tag?: string) {
  if (!ops.length || store.readOnly) return;
  if (store.truth) return guard.blocked();
  const back = store.D.apply(ops);
  const last = store.past[store.past.length - 1];
  if (tag && last?.tag === tag) last.ops = [...back, ...last.ops];
  else store.past.push({ tag, ops: back });
  if (store.past.length > 500) store.past.shift();
  store.future = [];
  after();
}

function step(from: Step[], to: Step[]) {
  if (store.truth) return guard.blocked();
  const s = from.pop();
  if (!s) return;
  to.push({ ops: store.D.apply(s.ops) });
  after();
}
export const undo = () => step(store.past, store.future);
export const redo = () => step(store.future, store.past);

export function load(data: DiagramData, dirty = false) {
  store.D = new Diagram(data); // throws on a bad file, before anything is lost
  store.truth = null;
  store.marks = null;
  store.past = [];
  store.future = [];
  store.S = [];
  store.edge = null;
  store.dirty = dirty;
  tell('load');
}

/** Puts another copy of the diagram on screen (see store.truth). */
export function swapTo(shown: Diagram, truth: Diagram | null, marks: typeof store.marks) {
  store.D = shown;
  store.truth = truth;
  store.marks = marks;
  store.S = [];
  store.edge = null;
  tell('swap');
}

export function select(ns: Box | Box[], edge: Edge | null = null) {
  if (store.truth) return; // nothing to edit, so nothing to select
  store.S = (Array.isArray(ns) ? ns : [ns]).filter((n) => n && up(n));
  store.edge = edge;
  tell('select');
}
