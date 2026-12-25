// Shows changes to the diagram while they are still being made, such as a box under the pointer. What is shown is put
// back before anything else happens, so the undo history only ever sees the finished change.
import { forget, view } from './camera';
import { swap, type Op } from './model';
import { change, store } from './store';

/** The changes that can be shown this way: those to what boxes and arrows are like. */
export type Tweak = Extract<Op, { t: 'set' | 'eset' }>;

export class Preview {
  /** What is shown now. */
  tweaks: readonly Tweak[] = [];
  private back: (() => void)[] = [];

  /** Shows these changes instead of the ones shown before. They start from how things were at first. */
  show(tweaks: Tweak[]) {
    this.takeBack();
    const { byId, edgeById } = store.D;
    for (const o of tweaks)
      if (o.t === 'set') this.put(byId.get(o.id), o.v);
      else this.put(edgeById.get(o.id), o.v);
    this.tweaks = tweaks;
    forget();
  }
  private put<T extends object>(target: T | undefined, v: Partial<T>) {
    if (!target) return; // it was deleted meanwhile
    const was = swap(target, v);
    this.back.unshift(() => swap(target, was));
  }

  /** Puts everything back as it was. */
  takeBack() {
    for (const f of this.back.splice(0)) f();
    this.tweaks = [];
    forget();
    view.draw();
  }

  /** Makes what is shown, or something else in its place, as one step to undo. */
  keep(ops: Op[] = [...this.tweaks]) {
    this.takeBack();
    change(ops);
  }
}
