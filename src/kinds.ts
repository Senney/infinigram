// What each type of box is: its name, what it holds, when it opens, its size and its colours. A new type needs only an
// entry here, and a row in library.ts to offer it in the panel. No drawing or browser code.
import type { Tone } from './theme';

export interface KindDef<K extends string = string> {
  label: string;
  /** What a box drawn inside it starts out as. */
  next?: K;
  /** Set for what holds nothing and never opens: a card with words on it, words alone, or a freehand line. */
  leaf?: 'card' | 'words' | 'line';
  /** Drawn as one line: name on the left, type on the right. Arrows meet it at the left or right only. */
  row?: boolean;
  /** Only marks off an area: it takes the colour of what is behind it, and arrows run across it. */
  frame?: boolean;
  /** Holds a list of rows, so its title is larger and it grows with them. */
  list?: boolean;
  /** Rows of this type go above the others in the list. */
  first?: K;
  /** Several of them are laid out from left to right. */
  across?: boolean;
  /** Shows less of its description when closed, and not what is inside. */
  brief?: boolean;
  /** On the outermost canvas, a box drawn beside one of these is one too. */
  spreads?: boolean;
  /** Starts to open when it is this many pixels big, and is fully open that much later. */
  opens?: { from: number; over: number; by?: 'width' };
  /** Its width in pixels when it is placed by hand. */
  placed?: number;
  /** For boxes placed by an AI app: its width next to that of others, and its height over its width. */
  scale?: number;
  ratio?: number;
  colors?: { fill?: Tone; ink?: Tone; dim?: Tone; dash?: boolean; dark?: boolean };
}
const define = <K extends string>(defs: Record<K, KindDef<NoInfer<K>>>) => defs;

const ROW = { row: true, placed: 300, ratio: 0.1, colors: { fill: 'row' } } as const;

export const KIND = define({
  system: { label: 'System', next: 'service', spreads: true },
  app: { label: 'App', next: 'component' },
  service: { label: 'Service', next: 'component' },
  component: { label: 'Component', next: 'class', colors: { fill: 'stone' } },
  class: { label: 'Class', next: 'method', list: true, first: 'field', opens: { from: 165, over: 45, by: 'width' } },
  field: { ...ROW, label: 'Field' },
  method: { ...ROW, label: 'Method', next: 'step' },
  step: { label: 'Step', next: 'step', brief: true },
  state: { label: 'State', next: 'state', colors: { fill: 'state', dim: 'ink' } },
  database: {
    label: 'Database',
    next: 'table',
    colors: { fill: 'deep', ink: 'deepInk', dim: 'deepDim', dark: true },
  },
  // An ERD is about its columns, so tables open early.
  table: { label: 'Table', next: 'column', list: true, across: true, opens: { from: 130, over: 50, by: 'width' } },
  column: { ...ROW, label: 'Column', next: 'state' },
  queue: { label: 'Queue', colors: { fill: 'queue', dim: 'ink' } },
  external: { label: 'External system', colors: { fill: 'ext', dash: true } },
  actor: { label: 'Person' },
  group: { label: 'Boundary', next: 'service', frame: true, opens: { from: 70, over: 50 }, placed: 320, scale: 1.6 },
  note: { label: 'Sticky note', leaf: 'card', scale: 0.7, ratio: 0.9, colors: { fill: 'note' } },
  text: { label: 'Text', leaf: 'words' },
  ink: { label: 'Drawing', leaf: 'line' },
});
export type Kind = keyof typeof KIND;
export const KIND_NAMES = Object.keys(KIND) as Kind[];

/** What a type is. Files from a later version can hold types that are not known here: those are plain boxes. */
export const kindOf = (k: Kind): KindDef<Kind> => KIND[k] ?? { label: k };
export const labelOf = (k: Kind) => kindOf(k).label;
/** What a box drawn inside this type starts out as. */
export const nextIn = (k: Kind): Kind => kindOf(k).next ?? 'component';

export const isLeaf = (k: Kind) => !!kindOf(k).leaf;
export const isRow = (k: Kind) => !!kindOf(k).row;
export const isFrame = (k: Kind) => !!kindOf(k).frame;
export const isWords = (k: Kind) => kindOf(k).leaf === 'words';
export const isInk = (k: Kind) => kindOf(k).leaf === 'line';
/** Arrows and their labels keep clear of these. */
export const isSolid = (k: Kind) => !isLeaf(k) && !isFrame(k);
/** AI apps can add and change these. Words and freehand lines are only made by hand. */
export const isSuggestable = (k: Kind) => !isWords(k) && !isInk(k);
