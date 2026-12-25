// What a model can read: the diagram as text, one level at a time. No screen or browser code.
import { isInk, isLeaf, labelOf } from './kinds';
import { UNIT, interiorH, type Box, type Diagram, type Edge } from './model';
import { behind } from './steer';

const MAX_BOXES = 400,
  MAX_ARROWS = 200;
const flat = (t: string, max = 160) => {
  const s = t.replace(/\s+/g, ' ').trim();
  return s.length > max ? s.slice(0, max - 1) + '…' : s;
};
export const label = (n: Box) => flat(n.name) || (isInk(n.kind) ? labelOf(n.kind) : 'Unnamed');
export const tag = (n: Box) => `${label(n)} #${n.id}`;
export const pathOf = (D: Diagram, n: Box) => D.path(n).map(label).join(' / ');

/** Finds the box a model means: "#id", a name, or the end of a path such as "Orders service / Checkout". */
export function locate(D: Diagram, ref: string): Box {
  const want = ref.trim();
  if (want.startsWith('#')) {
    const n = D.byId.get(want.slice(1));
    if (n) return n;
    throw new Error(`There is no box ${want}. Use find or outline to look up its id.`);
  }
  const low = want.toLowerCase(),
    found: Box[] = [];
  for (const n of D.byId.values()) {
    const name = label(n).toLowerCase();
    if (low === name || (low.endsWith(' / ' + name) && ('/ ' + pathOf(D, n).toLowerCase()).endsWith('/ ' + low)))
      found.push(n);
  }
  if (found.length === 1) return found[0];
  if (!found.length) {
    const n = D.byId.get(want);
    if (n) return n;
    throw new Error(`There is no box called "${flat(want)}". Use find or outline to see what is there.`);
  }
  const some = found.slice(0, 8).map((n) => `  ${pathOf(D, n)} #${n.id}`);
  throw new Error(`${found.length} boxes are called "${flat(want)}". Say which one by its id:\n${some.join('\n')}`);
}
export function locateArrow(D: Diagram, ref: string): Edge {
  const e = D.edgeById.get(ref.trim().replace(/^#/, ''));
  if (!e) throw new Error(`There is no arrow ${flat(ref)}. Use read on one of its boxes to see arrow ids.`);
  return e;
}

export function arrowLine(D: Diagram, e: Edge) {
  const [a, b] = D.ends(e),
    both = e.heads === 'both' || (e.tail && e.tail !== 'none');
  const ends = e.tail || e.head ? ` {${e.tail ?? 'none'} to ${e.head ?? 'arrow'}}` : '';
  return `${tag(a)} ${both ? '<->' : '->'} ${tag(b)}${e.label ? ` "${flat(e.label)}"` : ''}${ends} (arrow #${e.id})`;
}
const whole = (v: number) => String(Math.round(v * 10) / 10);
const place = (n: Box) => ` at x ${whole(n.x)}, y ${whole(n.y)}, size ${whole(n.w)} by ${whole(n.h)}`;
/** The points a line was given, and the boxes it passes behind. */
function pathLine(D: Diagram, e: Edge) {
  const over = behind(D, e),
    top = D.shared(...D.ends(e));
  return (
    (e.via ? `, path in ${tag(top)}: ${e.via.map(([x, y]) => `(${whole(x)}, ${whole(y)})`).join(' ')}` : '') +
    (over.length ? `, passes behind ${over.map(tag).join(', ')}` : '')
  );
}
function boxLine(n: Box, open: boolean) {
  const inside = !open && n.kids.length ? ` [${n.kids.length} inside]` : '';
  return `${tag(n)} (${labelOf(n.kind).toLowerCase()})${n.desc ? ': ' + flat(n.desc) : ''}${n.code ? ' [has code]' : ''}${inside}`;
}
function arrows(D: Diagram, list: Edge[], paths = false) {
  if (!list.length) return [];
  const out = [
    '',
    'Arrows:',
    ...list.slice(0, MAX_ARROWS).map((e) => '  ' + arrowLine(D, e) + (paths ? pathLine(D, e) : '')),
  ];
  if (list.length > MAX_ARROWS)
    out.push(`  … and ${list.length - MAX_ARROWS} more. Ask about a smaller box to see them.`);
  return out;
}

/** The boxes inside a box, to a depth, and the arrows among them. */
export function outline(D: Diagram, at: Box, depth = 2): string {
  const lines = [`${D.path(at).slice(0, -1).map(label).concat('').join(' / ')}${boxLine(at, true)}`],
    seen = new Set([at.id]);
  let left = 0;
  // Level by level, so that a big first branch does not hide the ones beside it.
  let level = [at];
  const listed = new Set<Box>();
  for (let d = 0; d < depth && level.length; d++) {
    const next: Box[] = [];
    for (const n of level)
      for (const k of n.kids) {
        if (isInk(k.kind)) continue;
        if (listed.size >= MAX_BOXES) left++;
        else {
          listed.add(k);
          seen.add(k.id);
          next.push(k);
        }
      }
    level = next;
  }
  const walk = (n: Box, indent: string) => {
    for (const k of n.kids) {
      if (!listed.has(k)) continue;
      lines.push(
        indent +
          boxLine(
            k,
            k.kids.some((q) => listed.has(q)),
          ),
      );
      walk(k, indent + '  ');
    }
  };
  walk(at, '  ');
  if (!at.kids.length) lines.push('  Nothing inside.');
  if (left) lines.push(`  … and ${left} more. Ask for one of these boxes, or a smaller depth.`);
  const within = (n: Box) => D.path(n).some((p) => p !== D.root && p !== at && seen.has(p.id));
  const list =
    at === D.root && depth >= 1 ? D.edges : D.edges.filter((e) => D.ends(e).some((n) => n === at || within(n)));
  return [...lines, ...arrows(D, list)].join('\n');
}

/** Everything about one box, the arrows that cross its wall, and those between the boxes in it. */
export function read(D: Diagram, n: Box): string {
  const lines = [pathOf(D, n) + ' #' + n.id, 'Type: ' + labelOf(n.kind)];
  if (n.color) lines.push('Colour: ' + n.color);
  if (n.desc) lines.push('Description: ' + n.desc);
  if (n.code) lines.push('Code or notes:', n.code);
  if (n.kids.length)
    lines.push(
      '',
      `Inside: (positions are from its top left corner, and it is ${UNIT} wide and ${whole(interiorH(n))} high)`,
      ...n.kids.slice(0, MAX_BOXES).map((k) => '  ' + boxLine(k, false) + place(k)),
    );
  return [
    ...lines,
    ...arrows(
      D,
      D.edges.filter((e) => {
        const [a, b] = D.ends(e);
        return a === n || b === n || D.inside(a, n) !== D.inside(b, n) || D.shared(a, b) === n;
      }),
      true,
    ),
  ].join('\n');
}

/** Boxes whose name, description or code has the text in it. Names come first. */
export function find(D: Diagram, text: string, type = ''): string {
  const want = text.trim().toLowerCase(),
    kind = type.trim().toLowerCase(),
    hits: [number, Box][] = [];
  for (const n of D.byId.values()) {
    if (n === D.root || isInk(n.kind)) continue;
    if (kind && n.kind !== kind && labelOf(n.kind).toLowerCase() !== kind) continue;
    const name = n.name.toLowerCase();
    const score = name === want ? 0 : name.startsWith(want) ? 1 : name.includes(want) ? 2 : 3;
    if (score < 3 || n.desc.toLowerCase().includes(want) || n.code.toLowerCase().includes(want)) hits.push([score, n]);
  }
  if (!hits.length) return 'Nothing found.';
  hits.sort((a, b) => a[0] - b[0]);
  const out = hits
    .slice(0, 50)
    .map(
      ([, n]) =>
        `${pathOf(D, n)} #${n.id} (${labelOf(n.kind).toLowerCase()})${n.desc && !isLeaf(n.kind) ? ': ' + flat(n.desc) : ''}`,
    );
  if (hits.length > 50) out.push(`… and ${hits.length - 50} more. Search for something narrower.`);
  return out.join('\n');
}
