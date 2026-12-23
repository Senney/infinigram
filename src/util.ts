export const clamp = (v: number, a: number, b: number) => (v < a ? a : v > b ? b : v);
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const smooth = (t: number) => ((t = clamp(t, 0, 1)), t * t * (3 - 2 * t));
export const uid = () => 'n' + Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

type Props<T> = { [K in keyof T]?: T[K] };
export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props<HTMLElementTagNameMap[K]> = {},
  ...kids: (Node | string)[]
) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
}

export const isMac = /Mac|iP/.test(navigator.platform);
export const mod = isMac ? '⌘' : 'Ctrl+';

/** Small settings kept on this device. Storage can be switched off, so nothing may depend on it. */
export const prefs = {
  get: (k: string) => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  },
  set: (k: string, v: string) => {
    try {
      localStorage.setItem(k, v);
      return true;
    } catch {
      return false;
    }
  },
};
