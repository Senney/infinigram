// Changes suggested by an AI app: shown in place, then accepted or rejected by the person. Nothing else can apply them.
import { fly, frame, stop, view } from './camera';
import { suggested } from './paint';
import { closeEdit, toast } from './panels';
import { pointer } from './pointer';
import { propose, type Edit, type Proposal } from './propose';
import { change, guard, onChange, real, store, swapTo } from './store';
import { $, el } from './util';

export type State = 'waiting' | 'accepted' | 'rejected' | 'dropped';
interface Suggestion {
  id: number;
  who: string;
  edits: Edit[];
  ids: string[];
  /** Worked out against this state of the diagram. */
  rev: number;
  plan: Proposal;
  state: State;
  /** Why it was dropped. */
  why?: string;
}
let last: Suggestion | null = null,
  place = -1,
  count = 0;
const heard: (() => void)[] = [];
export const latest = () => last;
const waiting = () => (last?.state === 'waiting' ? last : null);
export const pending = () => waiting()?.plan ?? null;

/** Resolves when the person has decided, or after so many seconds. */
export function decided(seconds: number): Promise<void> {
  if (!waiting()) return Promise.resolve();
  return new Promise((done) => {
    const timer = setTimeout(done, seconds * 1000);
    heard.push(() => (clearTimeout(timer), done()));
  });
}

export function suggest(edits: Edit[], why: string, who: string) {
  const ids: string[] = [],
    plan = propose(real(), edits, ids); // throws, with nothing changed, when it does not work
  if (waiting()) finish('dropped', 'It was replaced by a newer suggestion.');
  last = { id: ++count, who, edits, ids, rev: real().rev, plan, state: 'waiting' };
  place = -1;
  $('rwho').textContent = `${who} suggests changes`;
  $('rwhy').textContent = why.slice(0, 600);
  const n = plan.lines.length;
  $('rcount').textContent = n === 1 ? '1 change' : `${n} changes`;
  $('rlines').replaceChildren(...plan.lines.map((l) => el('li', { textContent: l.replace(/ #\S+/g, '') })));
  $('rnext').hidden = plan.places.length < 2;
  $('review').hidden = false;
  view.foot = $('review').offsetHeight + 8;
  buttons();
  // Not in the middle of something: then it waits behind the Show button.
  if (!pointer.drag && !document.querySelector('dialog[open]') && $('edit').hidden) {
    show();
    next();
  }
  return last;
}

function buttons() {
  $('rshow').textContent = store.truth ? 'Hide' : 'Show';
}
/** Works the suggestion out again if the diagram changed since. */
function current(): Proposal | null {
  const s = waiting();
  if (!s) return null;
  if (s.rev !== real().rev)
    try {
      s.plan = propose(real(), s.edits, s.ids);
      s.rev = real().rev;
    } catch (err) {
      finish('dropped', 'The diagram changed, and it no longer fits. ' + (err as Error).message);
      toast('That suggestion no longer fits the diagram, so it was removed.');
      return null;
    }
  return s.plan;
}
/** The same view, on the other copy of the diagram. */
function swap(to: typeof store.D, truth: typeof store.D | null) {
  stop();
  let n = view.cam.f,
    same = to.byId.get(n.id);
  if (same) view.cam = { ...view.cam, f: same };
  else {
    while (!same) same = to.byId.get((n = store.D.up(n)!).id);
    view.cam = { f: same, x: 0, y: 0, k: 1 };
  }
  const lost = view.cam.k === 1 && view.cam.x === 0 && view.cam.y === 0;
  suggested.marks = truth ? pending()!.marks : null;
  swapTo(to, truth);
  if (lost) {
    view.cam = frame(same);
    view.draw();
  }
  buttons();
}
function show() {
  const plan = !store.truth && current();
  if (!plan) return;
  closeEdit(true);
  const again = current(); // closing the text box may have changed something
  if (again) swap(again.D, store.D);
}
function hide() {
  if (store.truth) swap(store.truth, null);
}
/** Flies to the next place where something changes. */
function next() {
  const plan = pending();
  if (!plan) return;
  if (!store.truth) show();
  if (!store.truth) return;
  place = (place + 1) % plan.places.length;
  const n = store.D.byId.get(plan.places[place]);
  if (n) void fly(n);
}
function finish(state: State, why?: string) {
  if (!last) return;
  hide();
  last.state = state;
  last.why = why;
  $('review').hidden = true;
  view.foot = 0;
  suggested.marks = null;
  heard.splice(0).forEach((f) => f());
}
function accept() {
  const plan = current();
  if (!plan) return;
  finish('accepted');
  change(structuredClone(plan.ops));
  toast('Changes accepted. Undo takes them all back.');
}

export function initReview() {
  guard.blocked = () => toast('Accept or reject the suggested changes first, or press Hide to keep editing.');
  $('rshow').onclick = () => (store.truth ? hide() : show());
  $('rnext').onclick = next;
  $('rno').onclick = () => finish('rejected');
  $('ryes').onclick = accept;
  onChange((what) => {
    if (what === 'load' && waiting()) finish('dropped', 'Another diagram was opened.');
  });
}
