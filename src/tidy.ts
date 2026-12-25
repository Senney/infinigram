// Tidying one level: works out where its boxes go, as changes to apply. No screen or browser code.
import { arrange, type Item } from './layout';
import { isLeaf, isRow, kindOf } from './kinds';
import { UNIT, interiorH, type Box, type Diagram, type Op } from './model';
import { clamp } from './util';

export const span = (ns: Box[]) => ({
  x0: Math.min(...ns.map((n) => n.x)),
  y0: Math.min(...ns.map((n) => n.y)),
  x1: Math.max(...ns.map((n) => n.x + n.w)),
  y1: Math.max(...ns.map((n) => n.y + n.h)),
});
export function tidyOps(D: Diagram, p: Box, ns: Box[], partial = false): Op[] {
  if (ns.length < 2) return [];
  const H = interiorH(p),
    head = Math.min(70, H * 0.2),
    moved = new Map<Box, Partial<Box>>();
  if (!partial && ns.every((n) => isRow(n.kind))) {
    // Rows of a class or table: one column, in the order they have now, sharing the height.
    const list = [...ns].sort((a, b) => a.y - b.y),
      gap = 10,
      total = list.reduce((s, n) => s + n.h, 0),
      free = H - head - 34 - gap * (list.length - 1);
    const k = Math.min(free / total, 1.6);
    let y = head + 14;
    for (const n of list) {
      moved.set(n, { x: 40, y, w: 920, h: n.h * k });
      y += n.h * k + gap;
    }
  } else {
    const links = D.linksBetweenKids(p).map(([a, b]): [string, string] => [a.id, b.id]),
      { x0, y0, x1, y1 } = span(ns);
    const area = partial
      ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
      : { x: 40, y: head + 24, w: UNIT - 80, h: Math.max(H - head - 64, 40) };
    const plan = arrange(
      ns.map((n): Item => ({ id: n.id, w: n.w, h: n.h })),
      links,
      area.w / Math.max(area.h, 1),
      ns.every((n) => !!kindOf(n.kind).across),
    );
    // On the open canvas and in a selection, sizes stay as they are. Inside a box, everything has to fit.
    const k = p === D.root || partial ? 1 : Math.min(area.w / plan.w, area.h / plan.h, 1.5);
    const cx = p === D.root || partial ? (x0 + x1) / 2 : area.x + area.w / 2,
      cy = p === D.root || partial ? (y0 + y1) / 2 : area.y + area.h / 2;
    for (const n of ns) {
      const at = plan.at.get(n.id)!;
      moved.set(n, { x: cx + (at.x - plan.w / 2) * k, y: cy + (at.y - plan.h / 2) * k, w: n.w * k, h: n.h * k });
    }
  }
  // Notes, text and drawings stay beside whichever box they were nearest.
  if (!partial)
    for (const note of p.kids) {
      if (!isLeaf(note.kind)) continue;
      const far = (n: Box) => Math.hypot(n.x + n.w / 2 - note.x - note.w / 2, n.y + n.h / 2 - note.y - note.h / 2);
      const near = ns.reduce((a, b) => (far(b) < far(a) ? b : a)),
        to = moved.get(near)!;
      const x = note.x + to.x! - near.x,
        y = note.y + to.y! - near.y;
      moved.set(
        note,
        p === D.root
          ? { x, y }
          : { x: clamp(x, 0, Math.max(0, UNIT - note.w)), y: clamp(y, 0, Math.max(0, H - note.h)) },
      );
    }
  const ops = [...moved]
    .filter(([n, v]) => Object.entries(v).some(([key, val]) => Math.abs((n[key as 'x'] ?? 0) - (val as number)) > 0.01))
    .map(([n, v]): Op => ({ t: 'set', id: n.id, v }));
  // Points that lines were given made sense for the old places, so lines between boxes that moved find their own way.
  const shifted = new Set(ops.map((o) => (o as { id: string }).id)),
    depth = D.path(p).length;
  for (const e of D.edgesIn(p)) {
    const ends = D.ends(e);
    if (e.via && D.shared(...ends) === p && ends.some((n) => shifted.has(D.path(n)[depth].id)))
      ops.push({ t: 'eset', id: e.id, v: { via: undefined } });
  }
  return ops;
}
