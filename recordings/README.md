# Recordings

What the app does, written down for the tests to compare with.

Most of this was recorded from the TypeScript (Electron) app that this code was written after. That app and its recorder are no longer in the tree. The last commits that have them are `9f28b40a69fef938ef60bd04901e5876a6c1d63c` (on `main`; the app) and `c2ae0eb29ed2612dfd0ffd09147b2c24f95c96aa` (the app, the recorder in `rust/reference/` and `rust/reference/README.md`, which tells how to run it).

## When behaviour is changed on purpose

The recordings now belong to this repository. A test that fails after an intended change means that the recording is out of date. The tests that compare whole drawings or gestures can save it anew:

```
UPDATE=1 cargo test --workspace --no-fail-fast
cargo test --workspace
UPDATE=1 node crates/desk/tests/mcp.mjs     (needs: cargo build -p infinigram-desk --example mcp)
```

The second command is needed: some tests only read files that others save, and may have run before them. Then read the diff and keep only what you meant to change. `UPDATE=1` accepts whatever comes out.

| Saved by `UPDATE=1` | Test | A new case |
| --- | --- | --- |
| `looks/*.svg.txt`, `-clicks.txt`, `-dots.txt` | `crates/scene/tests/looks.rs` | Add it to `tests/looks.json` or `tests/arrows.json`, with an empty file for each result |
| `scene/views.json` | `crates/scene/tests/views.rs` | Add its inputs to `views.json` |
| `looks/gestures.json`, `tests/gestures.json` | `crates/editor/tests/gestures.rs` | Add `{name, steps}` to the cases in `tests/gestures.json` |
| `looks/boxes.json` | `crates/editor/tests/boxes.rs` | A new type, shape or tile in core is picked up by the test |
| `mcp.json` | `crates/desk/tests/mcp.mjs` | Add the calls to the script |

The other files (the calculations, `scene/hits.json` and `tests/pictures.json`) have no update mode: change the few numbers or lines concerned by hand, from what the failing test prints. Text widths come from `scene/widths.json`. To measure texts that it lacks, see `crates/scene/tests/data/measure.mjs`.

Recordings are compared to the byte, so `.gitattributes` keeps their line endings the same on every system.

## Conventions

- Every file is one JSON object with a `cases` array, one case to a line, and sometimes other keys beside it. Each case has a short `name`. The exceptions are the diagram files in `scene/diagrams/` and `tests/diagrams/`.
- Numbers are JavaScript doubles in shortest round-trip form. There is no `NaN` or `Infinity`.
- A key that is `undefined` in JavaScript is left out. **In the `v` of a `set`, `eset` or `mv` change, `null` means "remove this property".**
- A point is `[x, y]`. A rectangle is `{x, y, w, h}`. An anchor is a rectangle with optional `mid`, `flat`, `shape`.
- A diagram is the file format, `{version?, root, edges?, assets?}`. All of them are valid input to the `Diagram` constructor. Some were written by hand and lack `version` or `assets`.
- A box or arrow is named by its id.
- "Camera" is `[box, x, y, k]`, or `{box, x, y, k}` in `scene/`.
- Ids that the app would make at random are fixed: see `propose.json` and `sql.json`.
- Paths to diagrams in `tests/` and `looks/` are from this folder.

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

Recorded in headless Chromium with the bundled fonts loaded and `--font-render-hinting=none`.

**`diagrams/<name>.json`**: the diagrams, as `toJSON()` gives them.

**`views.json`**: inputs `{name, diagram, W, H, theme, inset, readOnly, selected: [box], edge, marks: [[id, mark]] | null}` and `camera` (already rebased; set it as it is). `foot` is 0. Then the results:

| Key | What it is |
| --- | --- |
| `svg` | `paintScene` into an `SvgSurface` of `round(W)` by `round(H)`, without a style block. Selection, edge and inset are as given, so selection colours are in it (the app's own export clears them). |
| `start` | The box the drawing began at |
| `shown` | Number of boxes drawn |
| `boxes` | `[id, x, y, w, h, openness]` of each box drawn, in drawing order |
| `paths` | `[edge, pts, spot]` for each arrow that got a path: the layout's `paths`. `spot` is `[x, y, w, h, up]` of its label, or `null`. Empty for `thousands-fit`. |
| `here` | `here().id` |
| `dots` | `dots(edge)` for the selected arrow, `[{at, i, solid}]`, or `null` |
| `handles` | `handles(box)` when one box is selected and shows them, or `null` |
| `pictures` | Only with assets: `{id: [naturalWidth, naturalHeight]}`. Pictures are placed by these whole numbers. |

The `suggest-*` views are what the app shows while a suggestion waits. `suggest-add-3` is framed as the `picture` tool frames it (`pictureOf`).

**`hits.json`**: `{view, segments: [[edge, p, q]], anchors: [[edge, top, a, b] | [edge, null]], points: [{p, hit, room, edge, movable, grab?}]}`. After drawing the named view: `segments` is the layout's `hits` in order, `anchors` is `Positions::anchor(end, top)` for both ends of each arrow, and for each point `hit(p).id`, `room(p).id`, `hitEdge(p)?.id`, `movable(hit)`. `grab` (only with a selected arrow) is `grab(x, y, 10)`.

**`widths.json`** (keys `sizes`, `faces`): `{s, w, measure, fallback}`. `w[face][size]` is the canvas width of `s` with the font `"<weight> <size.toFixed(1)>px <family>"`, as `SvgSurface.measureText` has it. `measure` is `measure(s, 100)` (sans, weight 500). `fallback: true` marks text with characters outside the bundled fonts, whose width depends on the machine.

## What the Rust side has to do the same way

- **Rounding in text output.** `toFixed` rounds a tie away from zero (`0.125` gives `0.13`); Rust's `{:.2}` rounds to even. SVG numbers are `+v.toFixed(2)`, so `-0` is written `0` and trailing zeros go. Font sizes are `px.toFixed(1)` in both the measurement and the output.
- **`Math.sign` and `Math.round`.** `Math.sign(0)` is 0, but `0f64.signum()` is 1. `Math.round` takes halves upwards, also for negative numbers.
- **Stable sorts and first-wins ties** in routes, lanes, layout and `find`.
- **Order of `byId`.** It is the order boxes arrived, not their place in the tree. Undoing a delete puts the box at the end. `find` and the "which one" message of `locate` follow it.
- **Text lengths** are counted in UTF-16 units where `ask.ts` and `propose.ts` cut long text. A cut through an emoji leaves half of it; no case here does that.
- **Deleting a box keeps its arrows** in `apply`; the callers delete them first.
- **Excalidraw text without `fontSize`** is written `font-size="0"`, though 20 is used for its place.
- **Label widths** are measured at the size rounded to one decimal, the size the font is set with.
- **Not recorded:** the box that text is typed in, which is not part of the canvas.

## Drawings and gestures

| What | Where | Inputs |
| --- | --- | --- |
| Diagrams | `corpus/*.izd` | Plain diagram JSON |
| Exported SVG | `looks/*.svg.txt` | `tests/looks.json`, `tests/arrows.json` |
| What a click finds, and arrow dots | `looks/arrows-*-clicks.txt`, `-dots.txt` | `tests/arrows.json` |
| Gestures | `looks/gestures.json` | `tests/gestures.json` |
| What each type and shape does | `looks/boxes.json` | See below |

`tests/pictures.json` lists views of the canvas with a selection and overlay. No test compares pictures; `cargo run -p infinigram-scene --example view -- --case <name>` draws one to look at.

### Views: `tests/looks.json`, `tests/arrows.json`, `tests/pictures.json`

`cases`: `{name, diagram, W, H, inset, theme, camera, marks}`. `name` is the file name in `looks/` (without `.svg.txt`). `diagram` is a path. `camera` is already rebased. `marks` is `[[id, mark]]` while a suggestion is shown, else `null`; then `diagram` is the copy with the changes in it.

- The SVG of `looks.json` and `arrows.json` is an export: no selection, inset 0, no style block.
- `pictures.json` cases also have `selected`, `edge` and `overlay`. The picture is the canvas at one device pixel to a pixel: the scene drawn with that selection, then `overlay` on top.

### Comparing a `.svg.txt`

The file holds the SVG made shorter. Do the same to yours, in this order:

1. Remove the attributes `xml:space`, `dy`, `stroke-linecap`, `stroke-linejoin`.
2. Replace `font-family="…"` (with the space before it) by ` mono` if the family contains `Mono`, else by nothing.
3. Replace `<path d="…" transform` by `<icon d="…" transform`, keeping the first 12 characters of `d`.
4. Round every number with a decimal point to one decimal (`String(+(+v).toFixed(1))`).

Then compare line by line. Lines match if they are equal, or if they are equal with every number (`-?\d+(?:\.\d+)?`) replaced by `#` and each pair of numbers differs by at most 0.6.

### Clicks and dots

`-clicks.txt`: one line for each `y` from 60, below 740, in steps of 8, with one character for each `x` from 4, below 1276, in steps of 8. It is `.` where `hitEdge(x, y)` finds nothing, else the character `65 + (i mod 58)`, where `i` is the arrow's place in the diagram's `edges`. Dots at the end of a line are cut off. The clicks and dots of `arrows-x` use the same view as `arrows-x.svg.txt`.

`-dots.txt`: one line for each of the first 40 arrows, with that arrow selected: `<id>: ` and then `dots(edge)` joined by `; `, each written `point <i> at <x>,<y>` (solid) or `pull <i> at <x>,<y>`, with `x` and `y` rounded by `Math.round`.

### Gestures

`tests/gestures.json` has `W`, `H`, `origin` (of the canvas in the window), `camera` and `diagram`, which every gesture starts from, with nothing selected, the pointer tool, and the pointer at (640, 720). Its `cases`, in the order of `looks/gestures.json`, are `{name, steps, overlays, ops, changed, removed}`.

A step is a key, a note or an action:

| Step | Meaning |
| --- | --- |
| `"a"`, `"b"`, `"p"`, `"t"`, `"v"`, `"Escape"` | Press the key |
| `"+Key"`, `"-Key"` | Hold the key down (`Shift`, `Alt`, `Space`), let it go |
| `"see"`, `"picture"` | Write down the state |
| `"cancel"` | The touches are called off |
| `["down", x, y, button?]`, `["up", button?]` | Press and release the mouse; the button is `left` unless said |
| `["to", x, y, "more"?]` | Move the mouse. With `more`, `x, y` are added to where the last `dot` step was. |
| `["click", x, y]`, `["hover", x, y]` | Click; move without a button |
| `["touch", [x, y], …]` | The fingers that are down now. More than before starts a touch, fewer ends one, else they move. `["touch"]` lifts all. |
| `["select", box, …]`, `["pick", edge]` | Select boxes, or an arrow, without the mouse |
| `["dot", edge, i]` | Move to dot `i` of the arrow and press |
| `["pan", dx]` | Add `dx` to the camera's `x` |
| `["wheel", dy]`, `["wait", ms]` | Turn the wheel; wait |
| `["suggest"]`, `["reject"]` | Show the suggestion `set #C name "Archive"` (then put the camera back); reject it |

The result:

- `looks/gestures.json` is `{name: [line, …]}`. There is a line `then: …` for each `see` or `picture` and one `in the end: …`, then `nothing changed`, `one undo takes it back` or `one undo does not take all of it back`, then `more to undo: true|false`. The last two are taken after the text box, if any, has lost the focus.
- A state line is these joined by `; `: `selected <ids | arrow <id> | nothing>`, `cursor <css cursor of the canvas>`, `tool <id of the pressed tool button: tv, tb, ta, tt, tp>`, `root at <x>,<y>,<width of its rect, rounded>`, `view held in <id>` (only if not the root), `typing "<text>"` (only while the text box shows), `typing the label` (only while the arrow label field has the focus), then `<id>: <what>` for each box and arrow that is new or not as it was, then `<id>: gone`. A box is `<kind> "<name>" in <parent> at <x>,<y>,<w>,<h>`, each rounded to one decimal, then ` size <fs, one decimal>` and ` with <n | many if over 8> numbers` where it has them. An arrow is `arrow <from> to <to>`, then ` through <x>,<y> and …` (rounded) if it has `via`. New ids are `new1, new2, …` in the order the lines first name them.
- `overlays[i]` belongs to the `i`th state line. It is an SVG of what is drawn over the diagram at that moment: selection outlines, handles, arrow dots, and the gesture's own guides, frame, rings, link line or ink. Numbers are as `SvgSurface` writes them.
- `ops` is each list of changes given to `change()`, in order, up to `in the end`. Changes only previewed during a drag are not in it. `changed` holds each box (without `kids`, with `parent` and `index`) and each arrow (key `arrow <id>`) that is not as it was, with full precision; `removed` the ids that are gone. New ids are renamed as in the lines.

### `looks/boxes.json`

Each diagram is a root with one box, at camera (540, 340, 1) on the root.

| Key | Value |
| --- | --- |
| `type <kind>`, `shape <shape>` | A box `one` at (400, 300), 150 by 110 (40 high for rows), described `Words`; shapes are components with the icon `server`. `click`: boxes selected, panel parts shown, the type in the panel. `menu`: the right-click entries. `resized`: `[w, h, fs?]` after dragging the corner by (60, 10). `pulled`: the diagram after dragging from the dot on the right. `renames`, `renamed`: after F2 and typing. `doubleClick`. `drawnInside`: the selection after drawing a box inside it, when it is at (200, 150) and 700 by 480. |
| `library` | `"<tile number> <label>"` to `kind, shape?, icon?, w by h, colour?` of what the tile places |
| `type list` | The entries of the type list, `value: label` |
| `outline`, `found` | The rows of the outline, and the search results for `my`, each name and place joined by a new line |
| `tidy` | `[kind, x, y, w, h]` of the boxes after tidying, in a service, a table and a database |

## `mcp.json`

What the MCP server answers to an MCP client: for both ways of opening a session, the instructions, the tools with their schemas, and the answers to a script of calls against a pretend app. First recorded from the Electron app's `server.cjs`. `crates/desk/tests/link.rs` also holds saved request and reply lines of that server, so that the app keeps understanding it: people who connected an AI app to the Electron version still run it until they connect again.
