// The diagram itself, with no drawing or browser code in it.
// Every change goes through apply(ops), which returns the ops that undo it. The editor and the importers use it,
// and a command line tool or an MCP server can use the same calls later.

/** The inside of any box is always this many units wide, so depth costs no precision. */
export const UNIT = 1000;

export type Kind =
  | 'app'
  | 'service'
  | 'component'
  | 'class'
  | 'field'
  | 'method'
  | 'step'
  | 'state'
  | 'database'
  | 'table'
  | 'column'
  | 'queue'
  | 'external'
  | 'actor'
  | 'group'
  | 'note'
  | 'text'
  | 'ink'
  | 'system';

export type Shape = 'pill' | 'ellipse' | 'diamond' | 'hexagon' | 'slant' | 'cylinder' | 'icon';

export interface Box {
  id: string;
  kind: Kind;
  name: string;
  desc: string;
  code: string;
  /** Position and size, in the units of the box that holds this one. */
  x: number;
  y: number;
  w: number;
  h: number;
  kids: Box[];
  shape?: Shape;
  /** Name of a built-in icon. */
  icon?: string;
  /** Id of an imported picture in the diagram's assets. */
  img?: string;
  color?: string;
  /** Text size, for text only. */
  fs?: number;
  /** Points (0 to 1000 across the drawing) and pen width, for ink only. */
  pts?: number[];
  sw?: number;
}

export type End = 'none' | 'arrow' | 'open' | 'triangle' | 'diamond' | 'one' | 'zero-one' | 'many' | 'zero-many';

export interface Edge {
  id: string;
  /** Ids of boxes at any depth. */
  from: string;
  to: string;
  label?: string;
  dash?: number;
  color?: string;
  /** What is drawn at each end. Without these, `heads` applies. */
  tail?: End;
  head?: End;
  /** Points the line has to pass, in order, in the units of the smallest box that holds both ends. Without them it finds
   *  its own way. Replace this list rather than changing it, because copies share it. */
  via?: [number, number][];
  /** Used by files from version 0.1. */
  heads?: 'both' | 'none';
}

export interface Asset {
  name: string;
  src: string;
  ratio?: number;
}

export interface DiagramData {
  version?: number;
  root: Box;
  edges?: Edge[];
  assets?: Record<string, Asset>;
}

export type Op =
  | { t: 'add'; p: string; i?: number; n: Box }
  | { t: 'del'; id: string }
  | { t: 'set'; id: string; v: Partial<Box> }
  | { t: 'mv'; id: string; p: string; i?: number; v?: Partial<Box> }
  | { t: 'eadd'; e: Edge; i?: number }
  | { t: 'edel'; id: string }
  | { t: 'eset'; id: string; v: Partial<Edge> }
  | { t: 'asset'; id: string; v?: Asset };

/** Height of the inside of a box, in its own units. */
export const interiorH = (n: Box) => (UNIT * n.h) / n.w;

function swap<T extends object>(target: T, values: Partial<T>): Partial<T> {
  const was: Partial<T> = {};
  for (const key in values) {
    was[key] = target[key];
    if (values[key] === undefined) delete target[key];
    else target[key] = values[key] as T[typeof key];
  }
  return was;
}

export class Diagram {
  root: Box;
  edges: Edge[];
  assets: Record<string, Asset>;
  byId = new Map<string, Box>();
  edgeById = new Map<string, Edge>();
  /** Goes up by one with every change. */
  rev = 0;
  private parent = new Map<string, Box | null>();
  private edgeIndex: Map<string, Edge[]> | null = null;

  constructor(data: DiagramData) {
    if (!data?.root || !Array.isArray(data.root.kids)) throw new Error('This is not a diagram file.');
    this.root = data.root;
    this.assets = data.assets ?? {};
    this.link(this.root, null);
    this.edges = (data.edges ?? []).filter((e) => this.byId.has(e.from) && this.byId.has(e.to) && e.from !== e.to);
    for (const e of this.edges) {
      this.edgeById.set(e.id, e);
      if (!e.via) continue;
      const good =
        Array.isArray(e.via) && e.via.every((p) => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite));
      if (!good || !e.via.length) delete e.via;
    }
  }

  toJSON(): DiagramData {
    return { version: 3, root: this.root, edges: this.edges, assets: this.assets };
  }

  private link(n: Box, parent: Box | null) {
    n.kids ||= [];
    n.name ??= '';
    n.desc ??= '';
    n.code ??= '';
    if (parent && !(n.w > 0 && n.h > 0 && isFinite(n.x) && isFinite(n.y)))
      throw new Error(`Box "${n.name}" has no usable size or position.`);
    if (this.byId.has(n.id)) throw new Error('Two boxes share the id ' + n.id);
    this.byId.set(n.id, n);
    this.parent.set(n.id, parent);
    for (const k of n.kids) this.link(k, n);
  }

  private unlink(n: Box) {
    this.byId.delete(n.id);
    this.parent.delete(n.id);
    for (const k of n.kids) this.unlink(k);
  }

  up(n: Box): Box | null {
    return this.parent.get(n.id) ?? null;
  }

  /** From the outermost box down to n. */
  path(n: Box | null): Box[] {
    const p: Box[] = [];
    for (; n; n = this.up(n)) p.push(n);
    return p.reverse();
  }

  inside(n: Box | null, box: Box): boolean {
    for (; n; n = this.up(n)) if (n === box) return true;
    return false;
  }

  /** The smallest box that holds both. */
  shared(a: Box, b: Box): Box {
    const A = this.path(a);
    const B = this.path(b);
    let i = 0;
    while (A[i] && A[i] === B[i]) i++;
    return A[i - 1];
  }

  ends(e: Edge): [Box, Box] {
    return [this.byId.get(e.from)!, this.byId.get(e.to)!];
  }

  /** Arrows to draw inside a box: those that join two of its boxes, and those that pass through its wall. */
  edgesIn(n: Box): Edge[] {
    if (!this.edgeIndex) {
      const index = (this.edgeIndex = new Map<string, Edge[]>());
      const put = (q: Box, e: Edge) => {
        const list = index.get(q.id);
        if (list) list.push(e);
        else index.set(q.id, [e]);
      };
      for (const e of this.edges) {
        const [a, b] = this.ends(e);
        const top = this.shared(a, b);
        if (a === top || b === top) continue;
        put(top, e);
        for (const end of [a, b]) for (let q = this.up(end)!; q !== top; q = this.up(q)!) put(q, e);
      }
    }
    return this.edgeIndex.get(n.id) ?? [];
  }

  /** Arrows with an end in, or on, any of these boxes. */
  touching(boxes: Box[]): Edge[] {
    return this.edges.filter((e) => this.ends(e).some((end) => boxes.some((n) => this.inside(end, n))));
  }

  /** The arrows between the direct children of a box, each raised to the child it starts or ends in. */
  linksBetweenKids(n: Box): [Box, Box][] {
    const out: [Box, Box][] = [];
    for (const e of this.edgesIn(n)) {
      const [a, b] = this.ends(e);
      if (this.shared(a, b) !== n) continue;
      const depth = this.path(n).length;
      out.push([this.path(a)[depth], this.path(b)[depth]]);
    }
    return out;
  }

  /** Applies all the changes or none of them. Returns the changes that undo them. */
  apply(ops: Op[]): Op[] {
    const back: Op[] = [];
    try {
      for (const op of ops) {
        const bent = op.t === 'mv' ? this.bent(op.id) : [];
        back.unshift(this.one(op));
        // These come after the move when it is undone, so the points return to exactly where they were.
        back.splice(1, 0, ...this.keepBends(bent));
      }
    } catch (err) {
      for (const op of back) this.one(op);
      throw err;
    }
    this.rev++;
    return back;
  }

  /** A point in the units of one box, in the units of another. */
  convert([x, y]: [number, number], from: Box, to: Box): [number, number] {
    const top = this.shared(from, to);
    for (let n = from; n !== top; n = this.up(n)!) [x, y] = [n.x + (x * n.w) / UNIT, n.y + (y * n.w) / UNIT];
    for (const n of this.path(to).slice(this.path(top).length))
      [x, y] = [((x - n.x) * UNIT) / n.w, ((y - n.y) * UNIT) / n.w];
    return [x, y];
  }

  /** Arrows with points on the way, with an end in this box, and the box that those points are measured in. */
  private bent(id: string): [Edge, Box][] {
    const n = this.box(id);
    return this.edges
      .filter((e) => e.via && this.ends(e).some((end) => this.inside(end, n)))
      .map((e) => [e, this.shared(...this.ends(e))]);
  }
  /** After a move, keeps those points in the same place when they are now measured in another box. */
  private keepBends(bent: [Edge, Box][]): Op[] {
    return bent.flatMap(([e, was]) => {
      const now = this.shared(...this.ends(e));
      if (now === was) return [];
      return [this.one({ t: 'eset', id: e.id, v: { via: e.via!.map((p) => this.convert(p, was, now)) } })];
    });
  }

  private box(id: string): Box {
    const n = this.byId.get(id);
    if (!n) throw new Error('No box with id ' + id);
    return n;
  }

  private edge(id: string): Edge {
    const e = this.edgeById.get(id);
    if (!e) throw new Error('No arrow with id ' + id);
    return e;
  }

  private one(o: Op): Op {
    if (o.t !== 'set' && o.t !== 'asset') this.edgeIndex = null;
    switch (o.t) {
      case 'add': {
        const p = this.box(o.p);
        const i = o.i ?? p.kids.length;
        this.link(o.n, p);
        p.kids.splice(i, 0, o.n);
        return { t: 'del', id: o.n.id };
      }
      case 'del': {
        const n = this.box(o.id);
        const p = this.up(n);
        if (!p) throw new Error('The outermost box cannot be deleted.');
        const i = p.kids.indexOf(n);
        p.kids.splice(i, 1);
        this.unlink(n);
        return { t: 'add', p: p.id, i, n };
      }
      case 'set':
        return { t: 'set', id: o.id, v: swap(this.box(o.id), o.v) };
      case 'mv': {
        const n = this.box(o.id);
        const from = this.up(n);
        const to = this.box(o.p);
        if (!from || this.inside(to, n)) throw new Error('A box cannot go inside itself.');
        const i = from.kids.indexOf(n);
        from.kids.splice(i, 1);
        to.kids.splice(o.i ?? to.kids.length, 0, n);
        this.parent.set(n.id, to);
        return { t: 'mv', id: n.id, p: from.id, i, v: swap(n, o.v ?? {}) };
      }
      case 'eadd': {
        this.box(o.e.from);
        this.box(o.e.to);
        if (this.edgeById.has(o.e.id)) throw new Error('Two arrows share the id ' + o.e.id);
        this.edges.splice(o.i ?? this.edges.length, 0, o.e);
        this.edgeById.set(o.e.id, o.e);
        return { t: 'edel', id: o.e.id };
      }
      case 'edel': {
        const e = this.edge(o.id);
        const i = this.edges.indexOf(e);
        this.edges.splice(i, 1);
        this.edgeById.delete(o.id);
        return { t: 'eadd', e, i };
      }
      case 'eset':
        return { t: 'eset', id: o.id, v: swap(this.edge(o.id), o.v) };
      case 'asset': {
        const was = this.assets[o.id];
        if (o.v) this.assets[o.id] = o.v;
        else delete this.assets[o.id];
        return { t: 'asset', id: o.id, v: was };
      }
      default:
        throw new Error('Unknown change ' + (o as { t: string }).t);
    }
  }
}
