# Reference recordings

What the TypeScript app does, written down for the Rust tests. The recorder runs the real code in `src/`. Nothing is copied or rewritten.

## Record again

```
npm install
node rust/reference/record.mjs
```

It takes about 20 seconds, needs Node 22 and Playwright's Chromium (or `CHROME=/path/to/chrome`), and replaces `data/`. Two runs on one machine give identical files. Text widths, and so the drawn views, can change with another Chromium version or platform.

`node rust/reference/record.mjs <folder> <topic> ...` writes only those topics to another folder. Topics: `routes steer lanes layout tidy sql ask propose ops convert camera scene`. `layout` writes `dagre.json` too, `ops` writes `open.json` and `queries.json` too, `scene` writes `scene/`.

## Conventions

- Every file is one JSON object with a `cases` array, one case to a line, and sometimes other keys beside it. Each case has a short `name`. The exceptions are the diagram files in `scene/diagrams/`.
- Numbers are JavaScript doubles in shortest round-trip form. There is no `NaN` or `Infinity`.
- A key that is `undefined` in JavaScript is left out. **In the `v` of a `set`, `eset` or `mv` change, `null` means "remove this property".**
- A point is `[x, y]`. A rectangle is `{x, y, w, h}`. An anchor is a rectangle with optional `mid`, `flat`, `shape`.
- A diagram is the file format, `{version?, root, edges?, assets?}`. All of them are valid input to the `Diagram` constructor. Some were written by hand and lack `version` or `assets`.
- A box or arrow is named by its id.
- "Camera" is `[box, x, y, k]`, or `{box, x, y, k}` in `scene/`.
- Ids that the app would make at random are fixed: see `propose.json` and `sql.json`.

## Loading in Rust

- **Depth.** `scene/diagrams/deep.json` and `camera.json` go 120 boxes deep, about 250 levels of JSON. `serde_json` stops at 128 by default. Turn on `unbounded_depth` and call `disable_recursion_limit()`. Real diagram files can be this deep too.
- **Exact numbers.** Turn on `serde_json`'s `float_roundtrip`, or a number can be read one bit off.

## Calculations

| File | Case | Meaning |
| --- | --- | --- |
| `routes.json` | `{a, b, boxes, gap, others, direct, route, othersAsked, crossingsDirect, crossingsRoute}` | `direct` = `direct(a, b)`, `route` = `route(a, b, boxes, gap, others)`; `null` for no path. `others` is the list of paths the callback returns, `null` for no callback. `othersAsked` says whether it was called. In the last 20 cases `boxes`, `gap` and `others` are `null`: call `route(a, b)` with the defaults. `crossings…` = `crossings(path, boxes)`. |
| `routes.json` key `crossings` | `{name, pts, boxes, n}` | `n` = `crossings(pts, boxes)` |
| `steer.json` | `{a, b, via, boxes, gap, pts}` | `pts` = `steer(a, b, via, boxes, gap)`, or `null` |
| `steer.json` key `behind` | `{name, diagram, edges: [[edge, [box, …]], …]}` | `behind(D, edge)` for every arrow |
| `lanes.json` | `{strands: [{pts, a, b, via?}], walls, gap, eps, out}` | `out[i]` = the new points of `strands[i]` from `separate(strands, walls, gap, eps)` |
| `layout.json` | `{items: [{id, w, h}], links: [[from, to]], aspect, across, at: [[id, x, y]], w, h}` | `arrange(items, links, aspect, across)`. `aspect: null` means the default. `at` is in the order of `items`. |
| `dagre.json` | `{graph: {rankdir, nodesep, ranksep, marginx, marginy}, nodes: [{id, width, height}], edges: [[v, w]], out: {width, height, nodes: [[id, x, y]], edges: [[v, w, points]]}}` | One call to dagre made by `layout.ts`, noted on the way through. Nodes and edges are in the order they were added. `x, y` are middles. The name is `<layout case>-<call>`; calls are left-to-right, then top-to-bottom unless `across`. |
| `tidy.json` (key `diagrams`) | `{diagram, p, ns, partial, ops}` | `ops` = `tidyOps(D, box p, boxes ns, partial)` |

## Diagrams and changes

**`open.json`**: `{data, result, order}` or `{data, error}`. `data` goes into `new Diagram(data)`; `result` is its `toJSON()`, `order` the keys of `byId` in order.

**`ops.json`**: `{diagram, steps}`. Open `diagram`, then take the steps in turn on the same `Diagram`.

- A step that works: `{ops, back, after, order, undone, undoneOrder, redone, redoneOrder, rev}`. `back = apply(ops)`, then `after`, `order`. Then `again = apply(back)`, giving `undone`, `undoneOrder`. Then `apply(again)`, giving `redone`, `redoneOrder`. So each step leaves the diagram changed, and `rev` (the value after all three) goes up by 3.
- `undone: null` means equal in value to the diagram before the step. `redone: null` means equal to `after`. Key order is not compared; array order is.
- A step that fails: `{ops, error, after, order, rev}`. `error` is the message. `after: null` means the diagram is as it was.

**`queries.json`**: `{diagram, edgesIn: [[box, [edge]]], linksBetweenKids: [[box, [[a, b]]]], linksOf: [[box, [[edge, way, own, other]]]], ends: [[edge, tail, head]], wayOf: [{boxes, ways: [[edge, "in"|"out"|"both"|null]]}], touching: [{boxes, edges}]}`. Boxes with an empty list are left out. `endsOf` gives `ends`. Key `conversions`: `{diagram (name of a case), from, to, p, out, shared}`, where `out` = `convert(p, from, to)` and `shared` = `shared(from, to)`.

**`sql.json`**: `{sql, schema, box, edges, given}` or `{sql, schema, error}`. `schema` = `parseSql(sql)`. `box` and `edges` come from `schemaToBox(sql, given ?? "Database")`. Their ids are renamed: boxes `n1, n2, …` in pre-order, arrows `e1, e2, …` in list order.

**`ask.json`** (key `diagrams`): `{diagram, ops?, fn, args, result}` or `{…, error}`. Open the diagram, apply `ops` if present, call `fn`.

| `fn` | `args` | `result` |
| --- | --- | --- |
| `outline` | `[box, depth?]` | the text |
| `find` | `[text, type]` | the text |
| `read`, `tag`, `pathOf`, `label` | `[box]` | the text |
| `locate` | `[ref]` | id of the box |
| `locateArrow` | `[ref]` | id of the arrow |
| `arrowLine` | `[edge]` | the text |

**`propose.json`** (keys `ids`, `diagrams`): `{diagram, edits, ops, lines, notes, marks: [[id, mark]], places, after}` or `{diagram, edits, error}`. Call `propose(D, edits, ids)` with a copy of the top-level `ids`; new boxes and arrows take them in order. `after` is the proposal's `D.toJSON()`, in which deleted things are still there. `marks` and `places` are in the order they were set.

**`convert.json`**: `{text, assets: [{name, src, ratio}]}` or `{text, error}`, from `excalidrawIcons(text)`. `error: null` means the text is not JSON; the wording is the JSON reader's own.

## Camera (`camera.json`, key `diagrams`)

`cases`: `{diagram, W, H, inset, foot, start, moves}`. Set the window, open the diagram, set the camera to `frame(root)` and `rebase()`; that is `start`. Then each move, in turn, has `do` and its inputs, followed by `cam`, `here` (`geometry.here().id`) and `fitted` (`isFitted()`) after it.

| `do` | Inputs |
| --- | --- |
| `zoomAt` | `px, py, z` |
| `pan` | `dx, dy` |
| `wheel` | `e: {deltaMode, deltaX, deltaY, ctrlKey, metaKey, shiftKey}`, `x, y, pans` |
| `look` | `to`: camera, before `rebase` |
| `go` | `box`: `look(frame(box))` |

Key `frames`: `{diagram, W, H, inset, foot, extentRoot, frames: [[asked, box, x, y, k]]}`, the result of `frame(asked)` and of `extent(root)`.

Key `flights`: `{diagram, W, H, inset, foot, from, to, start, calm, ticks: [[t, box, x, y, k]], end, arrived}`. Start at `look(frame(from))`, call `fly(to)`, and run each waiting animation frame with time `t` in milliseconds. `t` starts at 1000 and goes up by the same step all the way through, across the hops of a long flight. The first tick of a hop sets that hop's start time. The list holds the camera after each tick. `calm` is reduced motion: no ticks.

## Scene (`scene/`)

Drawn in headless Chromium with the bundled fonts loaded and `--font-render-hinting=none`. The recorder first checks that its page gives byte for byte the same SVG as `__zoom.svg()` in the built app, for six views.

**`diagrams/<name>.json`**: the diagrams, as `toJSON()` gives them.

**`views.json`**: inputs `{name, diagram, W, H, theme, inset, readOnly, selected: [box], edge, marks: [[id, mark]] | null}` and `camera` (already rebased; set it as it is). `foot` is 0. Then the results:

| Key | What it is |
| --- | --- |
| `svg` | `paintScene` into an `SvgSurface` of `round(W)` by `round(H)`, without a style block. Selection, edge and inset are as given, so selection colours are in it (the app's own export clears them). |
| `start` | The box the drawing began at |
| `shown` | Number of boxes drawn |
| `boxes` | `[id, x, y, w, h, openness]` of each box drawn, in drawing order |
| `paths` | `[edge, pts, spot]` for each arrow that got a path: `drawn(edge)`. `spot` is `[x, y, w, h, up]` of its label, or `null`. Empty for `thousands-fit`. |
| `here` | `here().id` |
| `dots` | `dots(edge)` for the selected arrow, `[{at, i, solid}]`, or `null` |
| `handles` | `handles(box)` when one box is selected and shows them, or `null` |
| `pictures` | Only with assets: `{id: [naturalWidth, naturalHeight]}`. Pictures are placed by these whole numbers. |

The `suggest-*` views are what the app shows while a suggestion waits. `suggest-add-3` is framed as the `picture` tool frames it (`pictureOf`).

**`hits.json`**: `{view, segments: [[edge, p, q]], anchors: [[edge, top, a, b] | [edge, null]], points: [{p, hit, room, edge, movable, grab?}]}`. After drawing the named view: `segments` is `edgeHits` in order, `anchors` is `anchor(end, top)` for both ends of each arrow, and for each point `hit(p).id`, `room(p).id`, `hitEdge(p)?.id`, `movable(hit)`. `grab` (only with a selected arrow) is `grab(x, y, 10)`.

**`drags.json`**: `{diagram, go, W, H, camera, box, selected, from, to, alt, changed, removed}`. In the app: open the diagram, set the camera, select `selected`, press at `from`, move by way of the middle to `to`, let go. `alt` turns snapping off. A name with `resize` starts on the corner of a selected box. `changed` holds each box (without `kids`, with `parent` and `index`) and each arrow (key `arrow <id>`) that is not as it was.

**`widths.json`** (keys `sizes`, `faces`): `{s, w, measure, fallback}`. `w[face][size]` is the canvas width of `s` with the font `"<weight> <size.toFixed(1)>px <family>"`, as `SvgSurface.measureText` has it. `measure` is `measure(s, 100)` (sans, weight 500). `fallback: true` marks text with characters outside the bundled fonts, whose width depends on the machine.

## What the Rust side has to do the same way

- **Rounding in text output.** `toFixed` rounds a tie away from zero (`0.125` gives `0.13`); Rust's `{:.2}` rounds to even. SVG numbers are `+v.toFixed(2)`, so `-0` is written `0` and trailing zeros go. Font sizes are `px.toFixed(1)` in both the measurement and the output.
- **`Math.sign` and `Math.round`.** `Math.sign(0)` is 0, but `0f64.signum()` is 1. `Math.round` takes halves upwards, also for negative numbers.
- **Stable sorts and first-wins ties** in routes, lanes, layout and `find`.
- **Order of `byId`.** It is the order boxes arrived, not their place in the tree. Undoing a delete puts the box at the end. `find` and the "which one" message of `locate` follow it.
- **Text lengths** are counted in UTF-16 units where `ask.ts` and `propose.ts` cut long text. A cut through an emoji leaves half of it; no case here does that.
- **Deleting a box keeps its arrows** in `apply`; the callers delete them first.
- **Excalidraw text without `fontSize`** is written `font-size="0"`, though 20 is used for its place.
- **Not recorded:** text being typed over a box, and the dashed, dotted and guide lines drawn during a drag.
