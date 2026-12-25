// Stands between src/layout.ts and dagre, and notes what goes in and what comes out.
import * as real from '@dagrejs/dagre';

export const Graph = real.Graph;
export function layout(g, options) {
  const nodes = g.nodes().map((id) => ({ id, width: g.node(id).width, height: g.node(id).height }));
  const edges = g.edges().map(({ v, w }) => [v, w]);
  const graph = { ...g.graph() };
  real.layout(g, options);
  globalThis.__dagre?.push({
    graph,
    nodes,
    edges,
    out: {
      width: g.graph().width,
      height: g.graph().height,
      nodes: g.nodes().map((id) => [id, g.node(id).x, g.node(id).y]),
      edges: g.edges().map((e) => [e.v, e.w, (g.edge(e).points ?? []).map((p) => [p.x, p.y])]),
    },
  });
}
