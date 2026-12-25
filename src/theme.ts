import { COLORS } from './library';
import type { Box } from './model';
import { isRoot, up } from './store';
import { el, prefs } from './util';

export interface Look {
  fill: string;
  ink: string;
  dim: string;
  dash?: boolean;
  clear?: boolean;
  /** The fill is dark in the light theme too. */
  dark?: boolean;
}

const BASE = {
  bg: ['#e7e4df', '#171513'],
  ink: ['#171513', '#f1eeea'],
  dim: ['#5f5a54', '#aaa39b'],
  line: ['#a39d94', '#5b554e'],
  hot: ['#c8371e', '#ff7a5e'],
  inward: ['#1a5fc4', '#6db3ff'],
  white: ['#ffffff', '#26231f'],
  stone: ['#f3f1ed', '#1e1b18'],
  row: ['#f0ede8', '#312d28'],
  deep: ['#12444d', '#0e363e'],
  deepInk: ['#ffffff', '#eafcff'],
  deepDim: ['#b5d3d8', '#a5c9cf'],
  code: ['#201d1a', '#0e0c0b'],
  codeInk: ['#f3efe9', '#f3efe9'],
  ext: ['#d3cec6', '#2b2723'],
  state: ['#ffd9cf', '#5a2417'],
  note: ['#ffe08a', '#5c4710'],
  queue: ['#f7d9a0', '#4f3b16'],
};
export let P = {} as Record<keyof typeof BASE, string> & {
  fill: Record<string, string>;
  pen: Record<string, string>;
  /** For lines on a dark fill, whatever the theme. */
  dark: { hot: string; inward: string };
};

/** Reads the current light or dark colours. */
export function readTheme() {
  const probe = document.body.appendChild(el('i'));
  probe.style.color = 'light-dark(rgb(0, 0, 0), rgb(1, 1, 1))';
  const dark = getComputedStyle(probe).color === 'rgb(1, 1, 1)' ? 1 : 0;
  probe.remove();
  const pick = (c: Record<string, string[]>, from = 0) =>
    Object.fromEntries(Object.entries(c).map(([k, v]) => [k, v[from + dark]]));
  P = {
    ...pick(BASE),
    fill: pick(COLORS),
    pen: pick(COLORS, 2),
    dark: { hot: BASE.hot[1], inward: BASE.inward[1] },
  } as typeof P;
}
export function setTheme(t: string) {
  if (t) document.documentElement.dataset.theme = t;
  else delete document.documentElement.dataset.theme;
  prefs.set('zoom-theme', t);
}

export function look(n: Box): Look {
  const plain = n.kind !== 'note' && n.kind !== 'text' && n.kind !== 'ink' && n.kind !== 'group';
  if (n.color && plain) {
    const d = n.color === 'dark';
    return { fill: P.fill[n.color], ink: d ? '#f6f2ec' : P.ink, dim: d ? '#c9c2b8' : P.ink, dark: d };
  }
  switch (n.kind) {
    case 'database':
      return { fill: P.deep, ink: P.deepInk, dim: P.deepDim, dark: true };
    case 'component':
      return { fill: P.stone, ink: P.ink, dim: P.dim };
    case 'field':
    case 'method':
    case 'column':
      return { fill: P.row, ink: P.ink, dim: P.dim };
    case 'external':
      return { fill: P.ext, ink: P.ink, dim: P.dim, dash: true };
    case 'queue':
      return { fill: P.queue, ink: P.ink, dim: P.ink };
    case 'state':
      return { fill: P.state, ink: P.ink, dim: P.ink };
    case 'note':
      return { fill: n.color ? P.fill[n.color] : P.note, ink: n.color === 'dark' ? '#f6f2ec' : P.ink, dim: P.dim };
    case 'system':
      return { fill: isRoot(n) ? P.bg : P.white, ink: P.ink, dim: P.dim };
    case 'group': {
      let q = up(n)!;
      while (q.kind === 'group') q = up(q)!;
      const s = look(q);
      return { fill: s.fill, ink: s.ink, dim: s.dim, dash: true, clear: true, dark: s.dark };
    }
    default:
      return { fill: P.white, ink: P.ink, dim: P.dim };
  }
}
