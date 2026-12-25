// The editing commands. Each one is a single undo step.
import { carried, shifted } from './bend';
import { extent, fly, rebase, space, stop, view } from './camera';
import { boundsOf, covers, here, openness, rect, room } from './geometry';
import { arrange } from './layout';
import { KINDS, isLeaf, isRow, plural, type LibraryItem } from './library';
import { UNIT, interiorH, type Asset, type Box, type Edge, type Kind, type Op, type Shape } from './model';
import { measure, viaOf } from './paint';
import { change, isRoot, select, store, up } from './store';
import { parseSql } from './sql';
import { span, tidyOps } from './tidy';
import { clamp, uid } from './util';

export const hooks = { toast: (_: string) => {}, rename: (_: Box) => {} };

interface Fit {
  k: number;
  x: (v: number) => number;
  y: (v: number) => number;
}
/** A box's position and size after a change of units. */
export function scaled(n: Box, f: Fit): Partial<Box> {
  const v: Partial<Box> = { x: f.x(n.x), y: f.y(n.y), w: n.w * f.k, h: n.h * f.k };
  if (n.fs) v.fs = n.fs * f.k;
  if (n.sw) v.sw = n.sw * f.k;
  return v;
}
/** From the units of box a to those of box b, keeping the place on screen. */
export function between(a: Box, b: Box): Fit {
  const p = space(a),
    q = space(b),
    k = p.k / q.k;
  return { k, x: (v) => (p.x + v * p.k - q.x) / q.k, y: (v) => (p.y + v * p.k - q.y) / q.k };
}
/** The selected boxes, without those inside another selected box. */
export const roots = (ns = store.S) => ns.filter((n) => !ns.some((m) => m !== n && store.D.inside(n, m)));
export const make = (kind: Kind, o: Partial<Box> & { x: number; y: number; w: number; h: number }): Box => ({
  id: uid(),
  kind,
  name: '',
  desc: '',
  code: '',
  kids: [],
  ...o,
});
export function sizeText(t: string, fs: number) {
  const l = t.split('\n');
  return { fs, w: (Math.max(...l.map((s) => measure(s, 100)), 20) / 100) * fs, h: l.length * 1.3 * fs };
}

export function remove() {
  if (store.edge) return change([{ t: 'edel', id: store.edge.id }]);
  const ns = roots();
  if (ns.length)
    change([
      ...store.D.touching(ns).map((e): Op => ({ t: 'edel', id: e.id })),
      ...ns.map((n): Op => ({ t: 'del', id: n.id })),
    ]);
}

function copyOf(ns: Box[]) {
  const ids = new Map<string, string>();
  const again = (n: Box): Box => {
    const id = uid();
    ids.set(n.id, id);
    return { ...structuredClone({ ...n, kids: [] }), id, kids: n.kids.map(again) };
  };
  const boxes = ns.map(again);
  const edges = store.D.edges
    .filter((e) => ids.has(e.from) && ids.has(e.to))
    .map((e): Edge => ({ ...e, id: uid(), from: ids.get(e.from)!, to: ids.get(e.to)! }));
  return { boxes, edges };
}
export function duplicate() {
  const ns = roots();
  if (!ns.length) return;
  const loose = new Map(carried(ns).map(({ e, via, k }) => [via, shifted(via, 18, 18, k)])),
    c = copyOf(ns);
  for (const e of c.edges) if (e.via) e.via = loose.get(e.via) ?? e.via;
  change([
    ...c.boxes.map((n, i): Op => {
      const p = up(ns[i])!,
        d = 18 / space(p).k;
      n.x += d;
      n.y += d;
      return { t: 'add', p: p.id, n };
    }),
    ...c.edges.map((e): Op => ({ t: 'eadd', e })),
  ]);
  select(c.boxes);
}

interface Clip {
  boxes: Box[];
  edges: Edge[];
  assets: Record<string, Asset>;
}
export function toClip(): string | null {
  const ns = roots();
  if (!ns.length) return null;
  const b = boundsOf(ns),
    onScreen = new Map(
      carried(ns).map(({ e, via }) => [
        via,
        viaOf(e).map(([x, y]): [number, number] => [x - b.x - b.w / 2, y - b.y - b.h / 2]),
      ]),
    ),
    copy = copyOf(ns),
    c: Clip = { boxes: [], edges: copy.edges, assets: {} };
  for (const e of c.edges) if (e.via) e.via = onScreen.get(e.via) ?? e.via;
  copy.boxes.forEach((n, i) => {
    const r = rect(ns[i]),
      k = space(up(ns[i])!).k;
    c.boxes.push(Object.assign(n, scaled(n, { k, x: () => r.x - b.x - b.w / 2, y: () => r.y - b.y - b.h / 2 })));
  });
  const walk = (l: Box[]) =>
    l.forEach((n) => {
      if (n.img && store.D.assets[n.img]) c.assets[n.img] = store.D.assets[n.img];
      walk(n.kids);
    });
  walk(c.boxes);
  return JSON.stringify({ zoomDiagramClip: c });
}
/** Sizes on the clipboard are screen pixels, so a paste looks the same size at any depth. */
export function fromClip(c: Clip, x: number, y: number) {
  const p = room(x, y),
    s = space(p),
    ids = new Map<string, string>(),
    /** Which of the copied boxes each one is in. */
    root = new Map<string, number>();
  const again = (n: Box, i: number): Box => {
    const id = uid();
    ids.set(n.id, id);
    root.set(n.id, i);
    return { ...n, id, kids: (n.kids ?? []).map((k) => again(k, i)) };
  };
  const boxes = c.boxes.map(again);
  /** Points between two copied boxes are screen pixels too. Those inside one box are in its own units. */
  const bends = ({ via, from, to }: Edge): Partial<Edge> =>
    via && root.get(from) !== root.get(to)
      ? { via: via.map(([a, b]) => [(x + a - s.x) / s.k, (y + b - s.y) / s.k]) }
      : {};
  for (const n of boxes)
    Object.assign(n, scaled(n, { k: 1 / s.k, x: (v) => (x + v - s.x) / s.k, y: (v) => (y + v - s.y) / s.k }));
  change([
    ...Object.entries(c.assets ?? {})
      .filter(([k]) => !store.D.assets[k])
      .map(([id, v]): Op => ({ t: 'asset', id, v })),
    ...boxes.map((n): Op => ({ t: 'add', p: p.id, n })),
    ...(c.edges ?? [])
      .filter((e) => ids.has(e.from) && ids.has(e.to))
      .map((e): Op => ({ t: 'eadd', e: { ...e, ...bends(e), id: uid(), from: ids.get(e.from)!, to: ids.get(e.to)! } })),
  ]);
  select(boxes);
}
export function pasteText(text: string, x: number, y: number) {
  const p = room(x, y),
    s = space(p),
    t = text.slice(0, 5000);
  const n = make('text', { name: t, x: (x - s.x) / s.k, y: (y - s.y) / s.k, ...sizeText(t, 18 / s.k) });
  change([{ t: 'add', p: p.id, n }]);
  select(n);
}

// ---------- wrapping ----------
/** The box that would hold all of these with a margin and room for a title, and the change of units into it. */
function around(ns: Box[]) {
  const { x0, y0, x1, y1 } = span(ns),
    m = (x1 - x0) * 0.08,
    w = x1 - x0 + 2 * m,
    k = UNIT / w,
    top = m + w * 0.06,
    x = x0 - m,
    y = y0 - top;
  const fit: Fit = { k, x: (v) => (v - x) * k, y: (v) => (v - y) * k };
  return { x, y, w, h: y1 - y0 + m + top, fit };
}
export function group() {
  const ns = roots();
  if (!ns.length) return;
  const p = up(ns[0])!;
  if (ns.some((n) => up(n) !== p)) return hooks.toast('Pick boxes that sit in the same box to wrap them together.');
  if (ns.length === 1 && ns[0].kids.length && ns[0].kind === 'group') return ungroup(ns[0]);
  const { fit, ...at } = around(ns),
    box = make('group', { name: 'New boundary', ...at });
  change([{ t: 'add', p: p.id, n: box }, ...ns.map((n): Op => ({ t: 'mv', id: n.id, p: box.id, v: scaled(n, fit) }))]);
  select(box);
  hooks.rename(box);
}
function ungroup(b: Box) {
  const p = up(b)!,
    k = b.w / UNIT,
    fit: Fit = { k, x: (v) => b.x + v * k, y: (v) => b.y + v * k },
    kids = [...b.kids];
  change([
    ...store.D.edges.filter((e) => e.from === b.id || e.to === b.id).map((e): Op => ({ t: 'edel', id: e.id })),
    ...kids.map((n): Op => ({ t: 'mv', id: n.id, p: p.id, v: scaled(n, fit) })),
    { t: 'del', id: b.id },
  ]);
  select(kids);
}
/** Puts the whole diagram into one box, so there is room to draw what surrounds it. */
export function levelAbove() {
  const { root } = store.D,
    ns = [...root.kids];
  if (!ns.length) return hooks.toast('Draw something first. Then a level can go above it.');
  stop();
  const { fit, w, h } = around(ns),
    H = interiorH(root),
    k = Math.min(360 / w, (H * 0.5) / h);
  const box = make('system', {
    name: root.name,
    desc: root.desc,
    x: (UNIT - w * k) / 2,
    y: (H - h * k) / 2,
    w: w * k,
    h: h * k,
  });
  change([
    { t: 'add', p: root.id, n: box },
    ...ns.map((n): Op => ({ t: 'mv', id: n.id, p: box.id, v: scaled(n, fit) })),
    { t: 'set', id: root.id, v: { name: 'Landscape', desc: '' } },
  ]);
  select(box);
  // Start with the new box filling the window, then pull back to show the space around it.
  const r = extent(root);
  view.cam = {
    f: root,
    x: box.x + box.w / 2,
    y: box.y + box.h / 2,
    k: Math.min(view.W / box.w, view.H / box.h) || view.W / r.w,
  };
  rebase();
  void fly(root);
}

// ---------- arranging ----------
/** Tidies the selected boxes, or everything on the level you are looking at. */
export function tidy() {
  const chosen = roots().filter((n) => !isLeaf(n.kind)),
    p = chosen.length > 1 ? up(chosen[0])! : store.S.length === 1 && openness(store.S[0]) > 0.5 ? store.S[0] : here();
  if (chosen.length > 1 && chosen.some((n) => up(n) !== p))
    return hooks.toast('Pick boxes that sit in the same box to tidy them together.');
  const ops = tidyOps(
    store.D,
    p,
    chosen.length > 1 ? chosen : p.kids.filter((k) => !isLeaf(k.kind)),
    chosen.length > 1,
  );
  if (!ops.length) return hooks.toast('There is nothing to tidy here. Zoom into a box with something in it first.');
  const lines = ops.filter((o) => o.t === 'eset').length;
  change(ops);
  if (lines)
    hooks.toast(
      `Tidied. ${lines} steered ${plural('line', lines)} went back to an automatic path. Undo restores everything.`,
    );
}
export type Align = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' | 'across' | 'down';
export function align(how: Align) {
  const ns = roots();
  if (ns.length < 2 || ns.some((n) => up(n) !== up(ns[0])))
    return hooks.toast('Pick boxes that sit in the same box to line them up.');
  const { x0, y0, x1, y1 } = span(ns),
    set = (n: Box, v: Partial<Box>): Op => ({ t: 'set', id: n.id, v });
  if (how === 'across' || how === 'down') {
    const [pos, size, from, to] = how === 'across' ? (['x', 'w', x0, x1] as const) : (['y', 'h', y0, y1] as const);
    const list = [...ns].sort((a, b) => a[pos] - b[pos]),
      gap = (to - from - ns.reduce((s, n) => s + n[size], 0)) / (ns.length - 1);
    let at = from;
    return change(
      list.map((n) => {
        const v = { [pos]: at };
        at += n[size] + gap;
        return set(n, v);
      }),
    );
  }
  change(
    ns.map((n) =>
      set(
        n,
        how === 'left'
          ? { x: x0 }
          : how === 'right'
            ? { x: x1 - n.w }
            : how === 'center'
              ? { x: (x0 + x1 - n.w) / 2 }
              : how === 'top'
                ? { y: y0 }
                : how === 'bottom'
                  ? { y: y1 - n.h }
                  : { y: (y0 + y1 - n.h) / 2 },
      ),
    ),
  );
}
export function stack(front: boolean) {
  const ns = roots();
  if (ns.length)
    change(
      (front ? ns : [...ns].reverse()).map((n): Op => ({
        t: 'mv',
        id: n.id,
        p: up(n)!.id,
        i: front ? up(n)!.kids.length - 1 : 0,
      })),
    );
}
export function paintWith(color: string) {
  const v = { color: color || undefined };
  if (store.edge) change([{ t: 'eset', id: store.edge.id, v }]);
  else change(store.S.map((n): Op => ({ t: 'set', id: n.id, v })));
}

// ---------- adding ----------
export function place(item: LibraryItem & { asset?: Asset }, x: number, y: number): Box {
  const p = room(x, y),
    s = space(p),
    pw = item.kind === 'group' ? 320 : item.shape === 'icon' ? 96 : isRow(item.kind) ? 300 : 170,
    ph = pw * (item.ratio ?? 0.76);
  const w = pw / s.k,
    h = ph / s.k,
    n = make(item.kind, { name: item.name, x: (x - s.x) / s.k - w / 2, y: (y - s.y) / s.k - h / 2, w, h });
  if (item.shape) n.shape = item.shape as Shape;
  if (item.icon && !item.plain) n.icon = item.icon;
  if (item.img) n.img = item.img;
  if (item.color) n.color = item.color;
  if (!isRoot(p)) {
    n.x = clamp(n.x, 0, Math.max(0, UNIT - w));
    n.y = clamp(n.y, 0, Math.max(0, interiorH(p) - h));
  }
  change([...(item.asset ? [{ t: 'asset', id: item.img!, v: item.asset } as Op] : []), { t: 'add', p: p.id, n }]);
  select(n);
  return n;
}
/** Somewhere near the middle of the window with nothing in the way. */
export function freeSpot(): [number, number] {
  const { W, H, inset } = view,
    x0 = (W + inset) / 2,
    y0 = H / 2;
  for (let i = 0; i < 60; i++) {
    const a = i * 2.4,
      d = 26 * Math.sqrt(i) * 2,
      x = x0 + Math.cos(a) * d * 1.5,
      y = y0 + Math.sin(a) * d;
    if (x < inset + 100 || y < 130 || x > W - 100 || y > H - 140) continue;
    if (
      !room(x, y).kids.some((k) => {
        const r = rect(k);
        return x + 90 > r.x && x - 90 < r.x + r.w && y + 70 > r.y && y - 70 < r.y + r.h;
      })
    )
      return [x, y];
  }
  return [x0, y0];
}

// ---------- SQL ----------
/** Turns a schema into a database box of tables, columns and allowed values, with an arrow for each foreign key. */
export function schemaToBox(sql: string, name = 'Database'): { box: Box; edges: Edge[] } {
  const { tables, keys } = parseSql(sql);
  if (!tables.length) throw new Error('No CREATE TABLE statements were found in that.');
  const ROW_H = 72,
    HEAD = 84,
    isKey = (t: string, c: string) => keys.some((k) => k.from === t && k.column === c);
  const boxes = new Map<string, Box>(),
    columns = new Map<string, Box>();
  for (const t of tables) {
    const inner = HEAD + Math.max(1, t.columns.length) * ROW_H + 24;
    const box = make('table', { name: t.name, x: 0, y: 0, w: 200, h: Math.max((200 * inner) / UNIT, 50) });
    const H = interiorH(box),
      top = Math.min(70, H * 0.2) + 14,
      row = (H - top - 20) / Math.max(1, t.columns.length);
    t.columns.forEach((c, i) => {
      const flags = [c.pk && 'PK', isKey(t.name, c.name) && 'FK'].filter(Boolean).join(', ');
      const col = make('column', {
        name: c.name,
        desc: [c.type, flags].filter(Boolean).join(', '),
        x: 40,
        y: top + i * row,
        w: 920,
        h: row - 8,
      });
      if (c.values.length) {
        // Zooming into a column shows the values it can take.
        const ch = interiorH(col),
          n = c.values.length,
          cols = Math.min(n, Math.max(1, Math.floor(ch > 200 ? 4 : 8))),
          rows = Math.ceil(n / cols),
          hd = Math.min(70, ch * 0.2) + 4;
        const w = (UNIT - 20 * (cols + 1)) / cols,
          h = Math.max(1, (ch - hd - 4 * (rows + 1)) / rows);
        col.kids = c.values.map((v, j) =>
          make('state', {
            name: v,
            shape: 'pill',
            x: 20 + (j % cols) * (w + 20),
            y: hd + 4 + Math.floor(j / cols) * (h + 4),
            w,
            h,
          }),
        );
      }
      columns.set(t.name + '.' + c.name, col);
      box.kids.push(col);
    });
    boxes.set(t.name, box);
  }
  const plan = arrange(
    [...boxes.values()].map((b) => ({ id: b.id, w: b.w, h: b.h })),
    keys.map((k): [string, string] => [boxes.get(k.from)!.id, boxes.get(k.to)!.id]),
    1.5,
    true,
  );
  const fit = (UNIT - 80) / plan.w,
    height = Math.max(plan.h * fit + 134, 420),
    pad = (height - 94 - plan.h * fit) / 2;
  const db = make('database', {
    name,
    desc: `${tables.length} tables`,
    shape: 'cylinder',
    x: 0,
    y: 0,
    w: UNIT,
    h: height,
  });
  for (const b of boxes.values()) {
    const at = plan.at.get(b.id)!;
    db.kids.push(Object.assign(b, { x: 40 + at.x * fit, y: 94 + pad / 2 + at.y * fit, w: b.w * fit, h: b.h * fit }));
  }
  const edges = keys
    .filter((k) => k.from !== k.to)
    .map((k): Edge => {
      const col = tables.find((t) => t.name === k.from)!.columns.find((c) => c.name === k.column)!;
      const pks = tables.find((t) => t.name === k.from)!.columns.filter((c) => c.pk).length,
        single = col.unique || (col.pk && pks === 1);
      return {
        id: uid(),
        from: columns.get(k.from + '.' + k.column)!.id,
        to: (columns.get(k.to + '.' + k.target) ?? boxes.get(k.to)!).id,
        label: '',
        tail: single ? 'zero-one' : 'zero-many',
        head: col.required ? 'one' : 'zero-one',
      };
    });
  return { box: db, edges };
}
export function importSql(sql: string, name?: string) {
  if (store.truth) throw new Error('Accept or reject the suggested changes first.');
  const { box, edges } = schemaToBox(sql, name),
    p = here(),
    H = isRoot(p) ? extent(p).h : interiorH(p),
    empty = !p.kids.length;
  // Beside what is there already on the open canvas; in a free spot inside a box.
  const w = Math.min(empty ? 420 : 260, (H * 0.6 * box.w) / box.h),
    h = (w * box.h) / box.w,
    e = extent(p);
  let x = (UNIT - w) / 2,
    y = (interiorH(p) - h) / 2;
  if (!empty && isRoot(p)) {
    x = e.x + e.w + 20;
    y = e.y + (e.h - h) / 2;
  } else if (!empty) {
    const s = space(p),
      [sx, sy] = freeSpot();
    x = clamp((sx - s.x) / s.k - w / 2, 0, UNIT - w);
    y = clamp((sy - s.y) / s.k - h / 2, 0, Math.max(0, H - h));
  }
  Object.assign(box, { x, y, w, h });
  change([{ t: 'add', p: p.id, n: box }, ...edges.map((edge): Op => ({ t: 'eadd', e: edge }))]);
  select([]);
  stop();
  void fly(box);
  hooks.toast(`Added ${box.kids.length} tables and ${edges.length} relationships.`);
}
export const kindName = (n: Box) => KINDS[n.kind];
export { covers };
