// Turns what a model asks for ("put Cache in Orders service, next to Checkout") into changes with positions.
// It works on a copy, so nothing here touches the person's diagram. No screen or browser code.
import { label, locate, locateArrow, pathOf, tag } from './ask';
import iconData from './icons.json';
import { COLORS, KINDS, LIBRARY, NEXT, isLeaf, isRow } from './library';
import { Diagram, UNIT, interiorH, type Box, type Edge, type End, type Kind, type Op, type Shape } from './model';
import { behind } from './steer';
import { tidyOps } from './tidy';
import { clamp, uid } from './util';

export type Side = 'above' | 'below' | 'left' | 'right';
/** A place that a line has to pass: a position in the box that holds both its ends, or a side of some box in there. */
export type Stop = { x: number; y: number } | { beside: string; side: Side };

export type Edit =
  | {
      do: 'add';
      in: string;
      name: string;
      key?: string;
      type?: string;
      description?: string;
      code?: string;
      color?: string;
      icon?: string;
      near?: string;
    }
  | {
      do: 'set';
      box: string;
      name?: string;
      type?: string;
      description?: string;
      code?: string;
      color?: string;
      icon?: string;
    }
  | { do: 'move'; box: string; in: string; near?: string }
  | { do: 'connect'; from: string; to: string; label?: string; dashed?: boolean; tail?: End; head?: End; path?: Stop[] }
  | { do: 'set_arrow'; arrow: string; label?: string; dashed?: boolean; tail?: End; head?: End; path?: Stop[] }
  | { do: 'delete'; box?: string; arrow?: string }
  | { do: 'tidy'; in: string };

export type Mark = 'add' | 'change' | 'move' | 'delete';
export interface Proposal {
  /** What accepting it does. */
  ops: Op[];
  /** The diagram as it would be, except that what would be deleted is still there, marked. */
  D: Diagram;
  /** By the id of a box or an arrow. */
  marks: Map<string, Mark>;
  /** Boxes to look inside to see all the changes. */
  places: string[];
  /** One line for each change. */
  lines: string[];
  /** Things worth knowing about the result, for the model. */
  notes: string[];
}

const ENDS: End[] = ['none', 'arrow', 'open', 'triangle', 'diamond', 'one', 'zero-one', 'many', 'zero-many'];
const ICONS = iconData as unknown as Record<string, unknown>;

interface Look {
  kind: Kind;
  icon?: string;
  shape?: Shape;
  color?: string;
  ratio?: number;
}
function lookOf(type: string): Look {
  const t = type.trim().toLowerCase();
  for (const [, rows] of LIBRARY)
    for (const [name, icon, kind, shape, color, ratio] of rows)
      if (name.toLowerCase() === t) {
        const basic = rows === LIBRARY[0][1]; // basic shapes are placed without their icon
        return {
          kind: kind as Kind,
          ...(basic ? {} : { icon }),
          ...(shape ? { shape: shape as Shape } : {}),
          ...(color ? { color } : {}),
          ratio,
        };
      }
  const kind = (Object.entries(KINDS) as [Kind, string][]).find(([k, v]) => k === t || v.toLowerCase() === t)?.[0];
  if (!kind || kind === 'text' || kind === 'ink')
    throw new Error(`"${type}" is not a type of box. The tool lists them.`);
  return { kind };
}
const colour = (c: string) => {
  if (c && c !== 'none' && !(c in COLORS))
    throw new Error(`"${c}" is not a colour. Use ${Object.keys(COLORS).join(', ')} or none.`);
  return c === 'none' ? undefined : c || undefined;
};
const iconName = (i: string) => {
  if (i && !Object.hasOwn(ICONS, i))
    throw new Error(`There is no icon "${i}". Icons are named as in Lucide, such as "shield-check".`);
  return i || undefined;
};
const end = (e: End) => {
  if (!ENDS.includes(e)) throw new Error(`"${e}" is not an arrow end. Use ${ENDS.join(', ')}.`);
  return e;
};
const str = (v: unknown, max: number) => String(v ?? '').slice(0, max);

/** ids keeps the ids of new boxes and arrows the same when a suggestion is worked out again. */
export function propose(truth: Diagram, edits: Edit[], ids: string[] = []): Proposal {
  if (!edits.length) throw new Error('There are no changes in that.');
  const D = new Diagram({
    root: structuredClone(truth.root),
    edges: structuredClone(truth.edges),
    assets: { ...truth.assets },
  });
  const ops: Op[] = [],
    marks = new Map<string, Mark>(),
    lines: string[] = [],
    keys = new Map<string, Box>(),
    gone = new Set<Box>(),
    goneArrows = new Set<string>(),
    /** Boxes that need a position, by the box they are in, and what they should be next to. */
    loose = new Map<Box, Map<Box, Box | null>>(),
    tidied = new Set<Box>(),
    places = new Set<string>(),
    /** Paths wait until every box has its place. */
    paths = new Map<Edge, { path: Stop[]; change: number }>();
  let made = 0,
    at = 0;
  const id = () => (ids[made++] ??= uid());
  const run = (list: Op[]) => {
    ops.push(...structuredClone(list)); // a clean copy, because applying them goes on to change the boxes in them
    D.apply(list);
  };
  const get = (ref: string) => {
    const n = keys.get(ref.trim().replace(/^#/, '')) ?? locate(D, ref);
    if (D.path(n).some((p) => gone.has(p))) throw new Error(`${tag(n)} is being deleted, so nothing else can use it.`);
    return n;
  };
  const home = (ref: string) => {
    const p = get(ref);
    if (isLeaf(p.kind)) throw new Error(`${tag(p)} is a ${KINDS[p.kind].toLowerCase()}, which cannot hold boxes.`);
    return p;
  };
  const mark = (n: { id: string }, m: Mark) => {
    if (!marks.has(n.id)) marks.set(n.id, m);
  };
  const visit = (p: Box) => {
    while (marks.get(p.id) === 'add') p = D.up(p)!; // new boxes are seen from the place they were added to
    places.add(p.id);
  };
  const settle = (p: Box, n: Box, near?: string) => {
    const beside = near ? get(near) : null;
    if (beside && (D.up(beside) !== p || beside === n))
      throw new Error(`${tag(beside)} is not in ${tag(p)}, so nothing in there can go next to it.`);
    if (!loose.has(p)) loose.set(p, new Map());
    loose.get(p)!.set(n, beside);
  };
  /** How wide a new box should be, going by the ones around it. */
  const width = (p: Box, kind: Kind, shape?: Shape) => {
    if (isRow(kind)) return 920;
    const fresh = loose.get(p),
      ws = p.kids
        .filter((k) => !fresh?.has(k) && !isLeaf(k.kind) && !isRow(k.kind) && k.kind !== 'group' && k.shape !== 'icon')
        .map((k) => k.w)
        .sort((a, b) => a - b);
    const w = ws.length ? ws[ws.length >> 1] : 240;
    return Math.min(kind === 'group' ? w * 1.6 : kind === 'note' ? w * 0.7 : shape === 'icon' ? w * 0.5 : w, 600);
  };

  /** Rows keep their order from top to bottom, so a new one starts below the others, or below the one it goes next to. */
  const rowIn = (p: Box, near?: string): Partial<Box> => {
    const rows = p.kids.filter((k) => isRow(k.kind)),
      beside = near ? get(near) : null,
      hs = rows.map((k) => k.h).sort((a, b) => a - b);
    return {
      w: 920,
      h: hs.length ? hs[hs.length >> 1] : 72,
      x: 40,
      y: beside ? beside.y + beside.h / 2 : rows.length ? Math.max(...rows.map((k) => k.y + k.h)) : 0,
    };
  };

  const one = (e: Edit) => {
    switch (e.do) {
      case 'add': {
        const p = home(e.in),
          look: Look = e.type ? lookOf(e.type) : { kind: NEXT[p.kind] ?? 'component' },
          name = str(e.name, 2000);
        if (!name.trim()) throw new Error('Every new box needs a name.');
        const w = width(p, look.kind, look.shape),
          h = w * (look.ratio ?? (isRow(look.kind) ? 0.1 : look.kind === 'note' ? 0.9 : 0.76));
        const n: Box = {
          id: id(),
          kind: look.kind,
          name,
          desc: str(e.description, 4000),
          code: str(e.code, 40000),
          x: (UNIT - w) / 2,
          y: (interiorH(p) - h) / 2,
          w,
          h,
          kids: [],
        };
        if (isRow(n.kind)) Object.assign(n, rowIn(p, e.near));
        if (look.shape) n.shape = look.shape;
        const icon = iconName(e.icon ?? '') ?? look.icon,
          c = colour(e.color ?? '') ?? look.color;
        if (icon) n.icon = icon;
        if (c) n.color = c;
        if (e.key) {
          if (keys.has(e.key)) throw new Error(`Two new boxes have the key "${e.key}".`);
          keys.set(e.key, n);
        }
        settle(p, n, e.near);
        run([{ t: 'add', p: p.id, n }]);
        mark(n, 'add');
        visit(p);
        lines.push(`Add ${tag(n)} (${KINDS[n.kind].toLowerCase()}) in ${pathOf(D, p)}`);
        return;
      }
      case 'set': {
        const n = get(e.box),
          v: Partial<Box> = {};
        if (isLeaf(n.kind) && n.kind !== 'note') throw new Error(`${tag(n)} cannot be changed this way.`);
        if (e.name !== undefined) {
          if (!e.name.trim()) throw new Error('A name cannot be empty.');
          v.name = str(e.name, 2000);
        }
        if (e.description !== undefined) v.desc = str(e.description, 4000);
        if (e.code !== undefined) v.code = str(e.code, 40000);
        if (e.type !== undefined) {
          const look = lookOf(e.type);
          if (n === D.root || isLeaf(look.kind) !== isLeaf(n.kind))
            throw new Error(`${tag(n)} cannot become a ${e.type}.`);
          v.kind = look.kind;
          if (n.shape !== 'icon' && look.shape !== 'icon') v.shape = look.shape;
          if (look.icon) v.icon = look.icon;
        }
        if (e.icon !== undefined) v.icon = iconName(e.icon);
        if (e.color !== undefined) v.color = colour(e.color);
        if (!Object.keys(v).length) throw new Error(`Nothing to change on ${tag(n)}.`);
        const was = tag(n);
        run([{ t: 'set', id: n.id, v }]);
        mark(n, 'change');
        visit(D.up(n) ?? n);
        const what = Object.keys(e).filter((k) => k !== 'do' && k !== 'box');
        lines.push(
          v.name && v.name !== was
            ? `Change ${was}: ${what.join(', ')} (now ${label(n)})`
            : `Change ${was}: ${what.join(', ')}`,
        );
        return;
      }
      case 'move': {
        const n = get(e.box),
          p = home(e.in),
          from = D.up(n);
        if (!from || D.inside(p, n)) throw new Error(`${tag(n)} cannot go inside itself.`);
        const w = from === p ? n.w : width(p, n.kind, n.shape),
          k = w / n.w,
          v: Partial<Box> = { w, h: n.h * k };
        if (n.fs) v.fs = n.fs * k;
        if (n.sw) v.sw = n.sw * k;
        if (isRow(n.kind)) Object.assign(v, rowIn(p, e.near));
        loose.get(from)?.delete(n);
        settle(p, n, e.near);
        if (from === p) mark(n, 'move');
        else {
          run([{ t: 'mv', id: n.id, p: p.id, v }]);
          mark(n, 'move');
          // An arrow cannot join a box to one that now holds it.
          for (const a of D.edges) {
            const [x, y] = D.ends(a);
            if (D.inside(x, y) || D.inside(y, x)) goneArrows.add(a.id);
          }
        }
        visit(p);
        lines.push(`Move ${tag(n)} to ${pathOf(D, p)}`);
        return;
      }
      case 'connect': {
        const a = get(e.from),
          b = get(e.to);
        if (a === b || D.inside(a, b) || D.inside(b, a))
          throw new Error(`${tag(a)} and ${tag(b)} cannot be joined, because one holds the other.`);
        const text = str(e.label, 400);
        if (D.edges.some((q) => q.from === a.id && q.to === b.id && (q.label ?? '') === text && !goneArrows.has(q.id)))
          throw new Error(`${tag(a)} already has that arrow to ${tag(b)}.`);
        const edge: Edge = { id: id(), from: a.id, to: b.id, label: text };
        if (e.dashed) edge.dash = 1;
        if (e.tail || e.head) {
          edge.tail = end(e.tail ?? 'none');
          edge.head = end(e.head ?? 'arrow');
        }
        run([{ t: 'eadd', e: edge }]);
        if (e.path?.length) paths.set(D.edgeById.get(edge.id)!, { path: e.path, change: at });
        mark(edge, 'add');
        visit(D.shared(a, b));
        lines.push(`Connect ${tag(a)} to ${tag(b)}${text ? `: "${text}"` : ''}`);
        return;
      }
      case 'set_arrow': {
        const a = locateArrow(D, e.arrow),
          v: Partial<Edge> = {};
        if (e.label !== undefined) v.label = str(e.label, 400);
        if (e.dashed !== undefined) v.dash = e.dashed ? 1 : undefined;
        if (e.tail || e.head) {
          v.tail = end(e.tail ?? a.tail ?? (a.heads === 'both' ? 'arrow' : 'none'));
          v.head = end(e.head ?? a.head ?? (a.heads === 'none' ? 'none' : 'arrow'));
          v.heads = undefined;
        }
        if (!Object.keys(v).length && !e.path) throw new Error('Nothing to change on that arrow.');
        if (e.path) {
          paths.delete(a);
          if (e.path.length) paths.set(a, { path: e.path, change: at });
          else v.via = undefined;
        }
        run([{ t: 'eset', id: a.id, v }]);
        mark(a, 'change');
        const [x, y] = D.ends(a);
        visit(D.shared(x, y));
        lines.push(`Change the arrow from ${tag(x)} to ${tag(y)}`);
        return;
      }
      case 'delete': {
        if (!e.box === !e.arrow) throw new Error('Delete needs either a box or an arrow.');
        if (e.arrow) {
          const a = locateArrow(D, e.arrow),
            [x, y] = D.ends(a);
          goneArrows.add(a.id);
          visit(D.shared(x, y));
          lines.push(`Delete the arrow from ${tag(x)} to ${tag(y)}${a.label ? ` "${a.label}"` : ''}`);
          return;
        }
        const n = get(e.box!),
          p = D.up(n);
        if (!p) throw new Error('The outermost box cannot be deleted.');
        let inside = -1;
        const count = (q: Box) => {
          inside++;
          if (marks.get(q.id) === 'add') throw new Error(`${tag(n)} holds something this same suggestion adds.`);
          q.kids.forEach(count);
        };
        count(n);
        gone.add(n);
        visit(p);
        lines.push(`Delete ${tag(n)}${inside ? ` and the ${inside} inside it` : ''}`);
        return;
      }
      case 'tidy': {
        const p = home(e.in);
        tidied.add(p);
        visit(p);
        lines.push(`Tidy ${pathOf(D, p)}`);
        return;
      }
      default:
        throw new Error(`"${(e as { do: string }).do}" is not a kind of change.`);
    }
  };
  const attempt = (i: number, f: () => void) => {
    try {
      f();
    } catch (err) {
      throw new Error(
        `Change ${i + 1} (${edits[i]?.do}) does not work, so nothing was suggested. ${(err as Error).message}`,
      );
    }
  };
  edits.forEach((e, i) => {
    at = i;
    attempt(i, () => one(e));
  });

  // ---------- where the new boxes go ----------
  // A new table or class is as tall as its rows need.
  for (const n of D.byId.values())
    if (marks.get(n.id) === 'add' && (n.kind === 'table' || n.kind === 'class')) {
      const rows = n.kids.filter((k) => isRow(k.kind)).length;
      if (rows && rows === n.kids.length)
        run([{ t: 'set', id: n.id, v: { h: (n.w * Math.max(108 + 72 * rows, 300)) / UNIT } }]);
    }
  for (const [p, fresh] of loose) {
    if (tidied.has(p)) continue;
    const solid = p.kids.filter((k) => !isLeaf(k.kind)),
      settled = solid.filter((k) => !fresh.has(k));
    const all = () => run(tidyOps(D, p, solid));
    const unplaced = new Set(fresh.keys());
    if ((!settled.length && solid.length > 1) || (solid.length > 1 && solid.every((k) => isRow(k.kind)))) {
      all();
      solid.forEach((k) => unplaced.delete(k));
    }
    const joins = D.linksBetweenKids(p);
    for (const [n, near] of fresh) {
      if (!unplaced.has(n)) continue;
      const mates = near
        ? [near]
        : joins.flatMap(([a, b]) => (a === n ? [b] : b === n ? [a] : [])).filter((k) => !unplaced.has(k));
      const v = spot(
        D,
        p,
        n,
        p.kids.filter((k) => k !== n && !unplaced.has(k)),
        mates,
      );
      unplaced.delete(n);
      if (v) run([{ t: 'set', id: n.id, v }]);
      else {
        all();
        lines.push(`Rearrange ${pathOf(D, p)} to make room`);
        break;
      }
    }
  }
  for (const p of tidied) {
    const list = p.kids.filter((k) => !isLeaf(k.kind) && !gone.has(k));
    if (list.length > 1 && list.every((k) => isRow(k.kind))) {
      // The same height for every row, and in a class, fields above methods.
      const after = (k: Box) => (p.kind === 'class' && k.kind !== 'field' ? 1 : 0);
      list.sort((a, b) => after(a) - after(b) || a.y - b.y);
      run(list.map((k, i): Op => ({ t: 'set', id: k.id, v: { y: i * 72, h: 72 } })));
    }
    run(tidyOps(D, p, list));
  }

  // ---------- where the lines go ----------
  const notes: string[] = [];
  for (const [e, { path, change }] of paths) {
    if (goneArrows.has(e.id) || D.ends(e).some((n) => D.path(n).some((q) => gone.has(q)))) continue;
    attempt(change, () => run([{ t: 'eset', id: e.id, v: { via: path.map((s) => stopAt(D, e, s, get)) } }]));
    const over = behind(D, e).filter((n) => !gone.has(n)),
      [a, b] = D.ends(e);
    if (over.length)
      notes.push(`The arrow from ${tag(a)} to ${tag(b)} still passes behind ${over.map(tag).join(', ')}.`);
  }

  // Deletions come last, and are left out of D so that the person can see what would go.
  const top = [...gone].filter((n) => !D.path(D.up(n)).some((q) => gone.has(q)));
  for (const e of D.touching(top)) goneArrows.add(e.id);
  for (const a of goneArrows) {
    marks.set(a, 'delete');
    ops.push({ t: 'edel', id: a });
  }
  for (const n of top) {
    marks.set(n.id, 'delete');
    ops.push({ t: 'del', id: n.id });
  }
  return { ops, D, marks, places: [...places], lines, notes };
}

/** A place on the way of an arrow, in the units its points are in. */
function stopAt(D: Diagram, e: Edge, s: Stop, get: (ref: string) => Box): [number, number] {
  const top = D.shared(...D.ends(e));
  if (!('beside' in s)) {
    if (!Number.isFinite(s.x) || !Number.isFinite(s.y))
      throw new Error('A point on a path needs either x and y, or beside and side.');
    return [s.x, s.y];
  }
  const n = get(s.beside),
    p = D.up(n);
  if (!p || n === top || !D.inside(n, top))
    throw new Error(
      `${tag(n)} is not in ${tag(top)}, which holds both ends of the arrow, so it cannot pass beside it.`,
    );
  const away = { above: [0, -1], below: [0, 1], left: [-1, 0], right: [1, 0] }[s.side];
  if (!away) throw new Error(`"${s.side}" is not a side. Use above, below, left or right.`);
  // Halfway to whatever is next to it on that side, or a little way off.
  let room = UNIT * 0.026;
  for (const k of p.kids) {
    if (k === n || isLeaf(k.kind)) continue;
    const [gap, apart] = away[0]
      ? [away[0] > 0 ? k.x - n.x - n.w : n.x - k.x - k.w, k.y >= n.y + n.h || n.y >= k.y + k.h]
      : [away[1] > 0 ? k.y - n.y - n.h : n.y - k.y - k.h, k.x >= n.x + n.w || n.x >= k.x + k.w];
    if (!apart && gap > 0) room = Math.min(room, gap / 2);
  }
  const at: [number, number] = [n.x + n.w / 2 + away[0] * (n.w / 2 + room), n.y + n.h / 2 + away[1] * (n.h / 2 + room)];
  return D.convert(at, p, top).map((v) => +v.toFixed(3)) as [number, number];
}

/** A free place for a box, close to the ones it belongs with. Null when there is no room. */
function spot(D: Diagram, p: Box, n: Box, others: Box[], mates: Box[]): Partial<Box> | null {
  const open = p === D.root,
    H = interiorH(p);
  if (!others.length) {
    // Alone in there: in the middle, below the title.
    const head = open ? 0 : Math.min(70, H * 0.2),
      k = open ? 1 : Math.min(1, (UNIT * 0.8) / n.w, ((H - head) * 0.75) / n.h);
    return { w: n.w * k, h: n.h * k, x: (UNIT - n.w * k) / 2, y: head + (H - head - n.h * k) / 2 };
  }
  const mid = (k: Box) => [k.x + k.w / 2, k.y + k.h / 2],
    group = mates.length ? mates : others;
  const cx = group.reduce((s, k) => s + mid(k)[0], 0) / group.length,
    cy = group.reduce((s, k) => s + mid(k)[1], 0) / group.length;
  for (const k of open ? [1] : [1, 0.85, 0.7, 0.55]) {
    const w = n.w * k,
      h = n.h * k,
      gap = Math.min(w, h) * 0.45,
      least = gap * 0.5;
    const area = open
      ? {
          x0: Math.min(...others.map((o) => o.x)) - w - gap,
          y0: Math.min(...others.map((o) => o.y)) - h - gap,
          x1: Math.max(...others.map((o) => o.x + o.w)) + gap,
          y1: Math.max(...others.map((o) => o.y + o.h)) + gap,
        }
      : { x0: 25, y0: Math.min(70, H * 0.2) + 12, x1: UNIT - 25 - w, y1: H - 20 - h };
    if (area.x1 < area.x0 || area.y1 < area.y0) continue;
    const tries: [number, number, number][] = []; // x, y, and how much worse than its distance it is
    for (const m of mates) {
      const mx = m.x + (m.w - w) / 2,
        my = m.y + (m.h - h) / 2;
      tries.push(
        [m.x + m.w + gap, my, 0.7],
        [mx, m.y + m.h + gap, 0.7],
        [m.x - w - gap, my, 0.75],
        [mx, m.y - h - gap, 0.75],
      );
    }
    for (let i = 0; i <= 36; i++)
      for (let j = 0; j <= 36; j++)
        tries.push([area.x0 + ((area.x1 - area.x0) * i) / 36, area.y0 + ((area.y1 - area.y0) * j) / 36, 1]);
    let best: { x: number; y: number; cost: number } | null = null;
    for (const [x, y, worse] of tries) {
      if (x < area.x0 - 0.01 || y < area.y0 - 0.01 || x > area.x1 + 0.01 || y > area.y1 + 0.01) continue;
      const cost = Math.hypot(x + w / 2 - cx, y + h / 2 - cy) * worse;
      if (best && cost >= best.cost) continue;
      if (
        others.some((o) => x < o.x + o.w + least && o.x < x + w + least && y < o.y + o.h + least && o.y < y + h + least)
      )
        continue;
      best = { x, y, cost };
    }
    if (best) {
      const v: Partial<Box> = { x: clamp(best.x, area.x0, area.x1), y: clamp(best.y, area.y0, area.y1), w, h };
      if (n.fs) v.fs = n.fs * k;
      if (n.sw) v.sw = n.sw * k;
      return v;
    }
  }
  return null;
}
