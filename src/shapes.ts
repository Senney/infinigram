// What each shape is: its outline, where arrows meet it, and where its name and icon go. A new shape needs only an entry
// here, and a row in library.ts to offer it in the panel.
import type { Pt, Rect } from './routes';
import type { Surface } from './svg';

type Pen = Pick<Surface, 'moveTo' | 'lineTo' | 'closePath' | 'ellipse' | 'roundRect'>;
export type RectSide = 'left' | 'right' | 'top' | 'bottom';

export interface ShapeDef {
  /** Adds the outline to a path that was just begun. */
  outline(g: Pen, r: Rect): void;
  /** One more line, drawn over the outline. */
  detail?(g: Pen, r: Rect): void;
  /** Only an icon with its name below, so there is no outline to draw. */
  bare?: boolean;
  /** Arrows aim for the middle of a side, because the outline is further off elsewhere. */
  mid?: boolean;
  /** How far the outline is inside its rectangle, on one side of it. at goes from -1 to 1, from the left or the top. */
  inset?(r: Rect, side: RectSide, at: number): number;
  /** The name and description are centred. */
  center?: boolean;
  /** How far down the name is, as a part of the height: with an icon, with only a description, and alone. */
  name: { icon: number; words: number; alone: number };
  /** The top left corner of its icon, of size m. */
  icon(r: Rect, m: number): Pt;
  /** The widest that the name and the description can be, as a part of the width. */
  room?: { name: number; words: number };
  /** Its width in pixels when it is placed by hand, and next to that of others when an AI app places it. */
  placed?: number;
  scale?: number;
}

const polygon = (g: Pen, ...pts: Pt[]) => {
  pts.forEach((p, i) => (i ? g.lineTo(...p) : g.moveTo(...p)));
  g.closePath();
};
const sideways = (side: RectSide) => side === 'left' || side === 'right';
/** Half the size of the rectangle, from a side to the middle. */
const deep = (r: Rect, side: RectSide) => (sideways(side) ? r.w : r.h) / 2;

const CENTERED = {
  mid: true,
  center: true,
  name: { icon: 0.56, words: 0.42, alone: 0.5 },
  icon: (r: Rect, m: number): Pt => [r.x + (r.w - m) / 2, r.y + r.h * 0.2],
} as const;
const corner = ({ w, h }: Rect) => Math.min(w * 0.16, h * 0.4);
const slope = ({ w, h }: Rect) => Math.min(w * 0.12, h * 0.4);
const rim = ({ h }: Rect) => h * 0.09;

/** A box without a shape: a rectangle. */
export const PLAIN: ShapeDef = {
  outline: (g, { x, y, w, h }) => g.roundRect(x, y, w, h, Math.min(10, w * 0.03)),
  name: { icon: 0.45, words: 0.3, alone: 0.3 },
  icon: (r) => [r.x + r.w * 0.07, r.y + r.h * 0.11],
};

const define = <S extends string>(defs: Record<S, ShapeDef>) => defs;
export const SHAPE = define({
  pill: {
    ...CENTERED,
    outline: (g, { x, y, w, h }) => g.roundRect(x, y, w, h, Math.min(w, h) / 2),
    inset(r, side, at) {
      const round = Math.min(r.w, r.h) / 2,
        half = (sideways(side) ? r.h : r.w) / 2,
        over = Math.max(0, Math.abs(at) * half - (half - round));
      return round - Math.sqrt(Math.max(0, round * round - over * over));
    },
  },
  ellipse: {
    ...CENTERED,
    outline: (g, { x, y, w, h }) => g.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, 2 * Math.PI),
    inset: (r, side, at) => deep(r, side) * (1 - Math.sqrt(1 - at * at)),
  },
  diamond: {
    ...CENTERED,
    outline: (g, { x, y, w, h }) => polygon(g, [x + w / 2, y], [x + w, y + h / 2], [x + w / 2, y + h], [x, y + h / 2]),
    inset: (r, side, at) => deep(r, side) * Math.abs(at),
    room: { name: 0.66, words: 0.5 },
  },
  hexagon: {
    ...CENTERED,
    outline(g, r) {
      const { x, y, w, h } = r,
        d = corner(r);
      polygon(g, [x + d, y], [x + w - d, y], [x + w, y + h / 2], [x + w - d, y + h], [x + d, y + h], [x, y + h / 2]);
    },
    inset: (r, side, at) => (sideways(side) ? corner(r) * Math.abs(at) : 0),
  },
  slant: {
    ...CENTERED,
    outline(g, r) {
      const { x, y, w, h } = r,
        d = slope(r);
      polygon(g, [x + d, y], [x + w, y], [x + w - d, y + h], [x, y + h]);
    },
    // Its sides lean, so even their middles are off the rectangle.
    inset: (r, side, at) => (sideways(side) ? (slope(r) * (side === 'left' ? 1 - at : 1 + at)) / 2 : 0),
  },
  cylinder: {
    outline(g, r) {
      const { x, y, w, h } = r,
        e = rim(r);
      g.ellipse(x + w / 2, y + e, w / 2, e, 0, Math.PI, 2 * Math.PI);
      g.lineTo(x + w, y + h - e);
      g.ellipse(x + w / 2, y + h - e, w / 2, e, 0, 0, Math.PI);
      g.closePath();
    },
    detail(g, r) {
      const e = rim(r);
      g.ellipse(r.x + r.w / 2, r.y + e, r.w / 2, e, 0, 0, Math.PI);
    },
    name: { icon: 0.45, words: 0.36, alone: 0.36 },
    icon: (r, m) => [r.x + r.w * 0.93 - m, r.y + r.h * 0.24],
  },
  icon: {
    ...CENTERED,
    outline: PLAIN.outline,
    bare: true,
    name: { icon: 0.86, words: 0.86, alone: 0.86 },
    placed: 96,
    scale: 0.5,
  },
});
export type Shape = keyof typeof SHAPE;

/** What a shape is. Files from a later version can hold shapes that are not known here: those are rectangles. */
export const shapeOf = (n: { shape?: Shape }): ShapeDef => (n.shape && SHAPE[n.shape]) || PLAIN;
