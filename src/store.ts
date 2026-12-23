// The open diagram, what is selected, and the undo history. Other modules listen for changes with onChange.
import { Diagram, type Box, type DiagramData, type Edge, type Op } from './model';

interface Step {
  tag?: string;
  ops: Op[];
}

export const store = {
  D: null as unknown as Diagram,
  /** Selected boxes. */
  S: [] as Box[],
  /** Selected arrow. */
  edge: null as Edge | null,
  past: [] as Step[],
  future: [] as Step[],
  /** There are changes that are not in a file yet. */
  dirty: false,
};

type Listener = (what: 'load' | 'edit' | 'select') => void;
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
  if (!ops.length) return;
  const back = store.D.apply(ops);
  const last = store.past[store.past.length - 1];
  if (tag && last?.tag === tag) last.ops = [...back, ...last.ops];
  else store.past.push({ tag, ops: back });
  if (store.past.length > 500) store.past.shift();
  store.future = [];
  after();
}

function step(from: Step[], to: Step[]) {
  const s = from.pop();
  if (!s) return;
  to.push({ ops: store.D.apply(s.ops) });
  after();
}
export const undo = () => step(store.past, store.future);
export const redo = () => step(store.future, store.past);

export function load(data: DiagramData, dirty = false) {
  store.D = new Diagram(data); // throws on a bad file, before anything is lost
  store.past = [];
  store.future = [];
  store.S = [];
  store.edge = null;
  store.dirty = dirty;
  tell('load');
}

export function select(ns: Box | Box[], edge: Edge | null = null) {
  store.S = (Array.isArray(ns) ? ns : [ns]).filter((n) => n && up(n));
  store.edge = edge;
  tell('select');
}
