// The little of a browser that camera.ts, edit.ts and what they import touch when they are loaded.
export const motion = { matches: false };
export const frames: ((t: number) => void)[] = [];
Object.assign(globalThis, {
  matchMedia: () => motion,
  requestAnimationFrame: (f: (t: number) => void) => frames.push(f),
  cancelAnimationFrame: () => void (frames.length = 0),
});
