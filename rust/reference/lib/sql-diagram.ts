// The boxes that schemaToBox makes of a schema, with the random ids of uid() replaced by counted ones.
import './stubs';
import { schemaToBox } from '../../../src/edit';
import type { Box, Edge } from '../../../src/model';

export function sqlBoxes(sql: string, name?: string): { box: Box; edges: Edge[] } {
  const { box, edges } = schemaToBox(sql, name);
  const ids = new Map<string, string>();
  const walk = (n: Box) => {
    ids.set(n.id, 'n' + (ids.size + 1));
    n.id = ids.get(n.id)!;
    n.kids.forEach(walk);
  };
  walk(box);
  edges.forEach((e, i) => Object.assign(e, { id: 'e' + (i + 1), from: ids.get(e.from), to: ids.get(e.to) }));
  return { box, edges };
}
