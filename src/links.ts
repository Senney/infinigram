// Which way arrows run, seen from a box: into it, out of it, or both.
import type { Box, Diagram, Edge, End } from './model';

export type Way = 'in' | 'out' | 'both';

export function endsOf(e: Edge): { tail: End; head: End } {
  return {
    tail: e.tail ?? (e.heads === 'both' ? 'arrow' : 'none'),
    head: e.head ?? (e.heads === 'none' ? 'none' : 'arrow'),
  };
}

const points = (end: End) => end === 'arrow' || end === 'open' || end === 'triangle';
/** What the arrow shows is what counts, so one with only its tail pointing runs backwards. */
function flow(e: Edge): 'forward' | 'back' | 'both' {
  const { tail, head } = endsOf(e);
  if (points(tail)) return points(head) ? 'both' : 'back';
  return tail === 'none' && head === 'none' ? 'both' : 'forward';
}

/** How an arrow runs for these boxes and all that is in them. Null when it does not cross into or out of any. */
export function wayOf(D: Diagram, e: Edge, boxes: ReadonlySet<Box>): Way | null {
  if (!boxes.size) return null;
  /** The innermost of the boxes that holds an end. */
  const holder = (n: Box | null) => {
    while (n && !boxes.has(n)) n = D.up(n);
    return n;
  };
  const [a, b] = D.ends(e).map(holder);
  if (a === b) return null; // it touches none of them, or stays inside one
  if (a && b) return 'both';
  const f = flow(e);
  return f === 'both' ? f : (f === 'forward') === !!a ? 'out' : 'in';
}

export interface Link {
  e: Edge;
  way: Way;
  /** The box at the other end. */
  other: Box;
  /** The end on this side: the box itself, or something in it. */
  own: Box;
}
/** The arrows that run into or out of a box, those of everything inside it included. */
export function linksOf(D: Diagram, n: Box): Link[] {
  const p = D.up(n),
    self = new Set([n]),
    out: Link[] = [];
  // Every arrow that leaves a box is drawn in the box around it, so there is no need to go through them all.
  for (const e of p ? D.edgesIn(p) : []) {
    const way = wayOf(D, e, self);
    if (!way) continue;
    const [a, b] = D.ends(e),
      from = D.inside(a, n);
    out.push({ e, way, own: from ? a : b, other: from ? b : a });
  }
  return out;
}
