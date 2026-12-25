// Shared by the recorders: a seeded random generator, stand-ins for the clock, and the way files are written.
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import type { DiagramData, Op } from '../../../src/model';

export class Rng {
  private a: number;
  constructor(seed: string | number) {
    let h = 2166136261;
    for (const c of String(seed)) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
    this.a = h >>> 0;
  }
  next = () => {
    let t = (this.a = (this.a + 0x6d2b79f5) >>> 0);
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  num = (a: number, b: number) => a + this.next() * (b - a);
  int = (a: number, b: number) => Math.floor(this.num(a, b + 1));
  chance = (p: number) => this.next() < p;
  pick = <T>(list: readonly T[]) => list[Math.floor(this.next() * list.length)];
  some = <T>(list: readonly T[], n: number) => {
    const l = [...list];
    const out: T[] = [];
    while (out.length < n && l.length) out.push(l.splice(Math.floor(this.next() * l.length), 1)[0]);
    return out;
  };
}

// uid() in src/util.ts reads the clock and Math.random, so both are fixed.
const fixed = new Rng('uid');
Math.random = fixed.next;
Date.now = () => 0;

/** The folder the recordings go to, given by record.mjs. */
export const OUT = process.argv[2];

const check = (_: string, v: unknown) => {
  if (typeof v === 'number' && !Number.isFinite(v)) throw new Error('A recording holds a number JSON cannot: ' + v);
  return v;
};
export const json = (v: unknown) => JSON.stringify(v, check);

/** One case to a line, so that a difference between two recordings can be read. */
export function write(file: string, head: Record<string, unknown>, cases: unknown[]) {
  const to = path.join(OUT, file);
  mkdirSync(path.dirname(to), { recursive: true });
  const top = Object.entries(head)
    .map(([k, v]) => `${json(k)}:${json(v)},\n`)
    .join('');
  writeFileSync(to, `{${top}"cases":[\n${cases.map(json).join(',\n')}\n]}\n`);
  console.log(`${file}: ${cases.length} cases`);
}

export const clone = <T>(v: T): T => structuredClone(v);

/** In the changes of `set`, `eset` and `mv`, a property given as undefined is removed. JSON writes that as null. */
export function encodeOps(ops: Op[]): unknown[] {
  return ops.map((o) => {
    const c = JSON.parse(JSON.stringify(o));
    if ((o.t === 'set' || o.t === 'eset' || o.t === 'mv') && o.v)
      for (const [k, v] of Object.entries(o.v)) if (v === undefined) c.v[k] = null;
    return c;
  });
}

/** Every box, without what is in it but with its parent and place there, and every arrow. To see what changed. */
export function flat(d: DiagramData) {
  const out: Record<string, unknown> = {};
  const visit = (n: DiagramData['root'], p: string | null, i: number) => {
    const { kids, ...rest } = n;
    out[n.id] = { ...rest, parent: p, index: i };
    kids.forEach((k, j) => visit(k, n.id, j));
  };
  visit(d.root, null, 0);
  for (const e of d.edges ?? []) out['arrow ' + e.id] = e;
  return out;
}
