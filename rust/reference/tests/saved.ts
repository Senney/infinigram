// Stands in for test/saved.mjs while recording: notes what each comparison was made from.
import { compare as check, compareList } from '../../../test/saved.mjs';
import { drawn, views, type State } from './hooks';

export { compareList };
/** The real comparison still runs, so the recording is known to be of the same thing as test/looks/. */
export function compare(name: string, svg: string) {
  check(name, svg);
  const state = drawn.get(svg);
  if (!state) throw new Error('No state was noted for ' + name);
  const { camera, W, H, theme, diagram, marks } = state;
  // An exported SVG has no selection and keeps no room for the panel, whatever the window has.
  views.push({ name, camera, W, H, inset: 0, theme, diagram, marks });
}
export const clearPictures = () => {};
/** Pictures are not compared here. Gestures are recorded step by step instead. */
/* eslint-disable @typescript-eslint/no-explicit-any */
export async function comparePicture(p: any, name: string) {
  if (name.startsWith('gestures/')) return;
  views.push({
    name,
    ...(await p.raw(() => (window as any).__state())),
    overlay: await p.raw(() => (window as any).__overlay()),
  });
}
