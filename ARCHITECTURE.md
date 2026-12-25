# How it is built, and how it can grow

The diagram (`src/model.ts`) knows nothing about drawing, and the page knows nothing about the desktop beyond the calls in `src/desktop.d.ts`. That is what lets drawing move to the GPU, or AI be added, without a rewrite.

## Adding a type of box or a shape

`src/kinds.ts` has one entry for each type of box: what it holds, when it opens, its size and its colours. `src/shapes.ts` has one for each shape: its outline, where arrows meet it, and where its name goes. Everything else asks them, so no other file should compare a box's type or shape with a name. Add an entry there and a row in `src/library.ts`, and the panel, drawing, arrows, tidying and AI apps all know it. The tests save how each one looks and behaves.

## From a diagram to a picture

1. **Working it out.** `layout()` in `src/arrows.ts` takes a scene: a diagram, where it is looked at from, what is selected and which suggested changes to point out. It gives back every box on screen, how far open it is, the path of each arrow and the place of each label. It changes nothing, remembers nothing between calls, and needs no browser, so `npm test` can check it.
2. **Drawing it.** `src/paint.ts` draws that result and decides nothing about where things go. The window, PNG and SVG export and the pictures for AI apps differ only in the scene they ask for.

What was worked out for the last frame in the window is in `screen.layout`. Clicks on arrows and the dots for steering read it, so they always agree with what is on screen. Drawing on the GPU would mean another step 2.

## Adding something to do on the canvas

Each kind of drag is one function in `src/gestures.ts`: panning, framing, moving, resizing, steering, drawing, inking, linking and writing. It gives an object that says what happens on each move, at the end and when it is called off, and what to draw meanwhile. `START` in `src/pointer.ts` says which one a press starts, by tool and by what is under the pointer. Nothing else needs to know about it.

A gesture that changes what is there shows the change through a `Preview`: `show()` for how it would be now, `keep()` to make it one step to undo, `takeBack()` to leave no trace. Add the gesture to the list in `test/gestures.mjs`, which records it step by step.

## Speed

Measured by `npm run test:ui` on a made-up system of 102,051 boxes, flying between levels at 1280 by 800, on a Linux machine with no graphics card:

| Measure | Result |
| --- | --- |
| Time to load | About 0.1 seconds |
| Time to issue one frame's drawing, typical | 0.8 ms |
| Same, slowest 5% | 1.6 ms or more |
| Frame rate | Steady 60 a second |

These figures count the app's own work, not the time spent filling pixels. They were taken on one machine, so your screen may differ, above all at 4K.

It is fast because only what you can see gets drawn. A closed box skips everything inside it, so total size hardly matters. **What would slow it down is thousands of boxes on screen at once**, side by side at one level. That is the moment to move drawing to the GPU.

Known slow spots in big files: saving, and the recovery copy, write the whole file each time. Changing any arrow re-indexes all of them.

## Desktop shell

| Option | For | Against |
| --- | --- | --- |
| **Electron** (chosen) | Same Chromium engine on Windows, Mac and Linux, so one set of drawing behaviour to test | Large download, more memory |
| Tauri | Small download, Rust core | Uses [each system's own web view](https://v2.tauri.app/reference/webview-versions/): Chromium on Windows, WebKit on Mac and Linux, with the Linux version set by the distribution. One team's [six-month report](https://hackernoon.com/six-months-with-tauri-the-benefits-and-the-bill) put most of its broken-window reports down to the Linux web view and graphics stack |
| Fully native, in Rust | Highest ceiling | Text editing, menus and panels all have to be built. The leading 2D library, Vello, [calls itself alpha](https://docs.rs/crate/vello/0.12.1) |

The page only uses the calls listed in `src/desktop.d.ts`, so switching later is possible.

## Letting models work on diagrams (MCP)

Pictures are a poor way for a model to understand a diagram, and coordinates are a poor way for it to draw one. The nested model solves both: a diagram is an outline of named, typed boxes and the arrows between them, and a model can read that outline one level at a time, just as a person zooms.

### The tools

| Tool | What it does |
| --- | --- |
| `outline(box, depth)` | Names, types and arrows below a box, to a chosen depth. The model "zooms" by asking for more |
| `find(text, type)` | Finds boxes and returns their full path, such as `Online shop / Orders service / Checkout` |
| `read(box)` | Everything about one box, including its code and all arrows in and out or between what is inside. Also where the boxes are, and which arrows pass behind one |
| `picture(box)` | An image of one level, with any waiting suggestion, to check that a layout looks right |
| `show(box)` | Flies the person's view to a box, so a model can point at things |
| `suggest_changes(changes)` | A batch of add, set, move, connect, delete and tidy. All of it works or none is shown |
| `export_html(path, replace)` | Saves the whole diagram as one interactive, read-only HTML file |
| `suggestion_status(wait)` | Whether the person accepted or rejected it |

### Three rules that make it usable

1. **Models say what goes where, not at which pixel.** `src/propose.ts` finds a free spot near what a box belongs with, and falls back to the same layout code as the Tidy button. Lines are the exception: an arrow can be given a `path` of places to pass, each either a side of a box (`beside`, `side`) or `x` and `y`. They are worked out last, when every box has its place.
2. **Model edits arrive as suggestions.** They are worked out on a copy (`store.D` is the copy while it is shown, `store.truth` the real diagram). Accepting applies the same changes through `Diagram.apply()` as one undo step. If the person edits in the meantime, the suggestion is worked out again.
3. **Text inside a diagram is data.** The server tells models so, and no tool can change the diagram without the person pressing Accept.

### How it is connected

Claude starts `server.cjs` (from `mcp/server.ts`) and talks to it over standard input and output. For each request the server opens a named pipe (Windows) or socket file (Mac, Linux) to the running app, whose address and one-time password are in `link.json` in the app's settings folder. `electron/link.ts` passes the request to the page, and `src/link.ts` answers it.

The app copies the server to its settings folder at each start, so the path stays the same when the app is updated or unpacks itself somewhere new. The [MCP SDK](https://github.com/modelcontextprotocol/typescript-sdk) handles both the 2026-07-28 protocol and the earlier ones.

## Any model provider

Put one narrow interface between the app and the model: send messages and tool definitions, get back text and tool calls. Each provider gets a small adapter, plus one for local servers that take a custom address. The in-app assistant should use **the same tools as MCP**, so there is one set to build and test. Keys belong in the system's keychain, never in a diagram file.

## Suggested order

Done: automatic layout and reading a database schema (0.2), the MCP server (0.3).

1. Use it on a real system of yours, and note what gets in the way.
2. In-app assistant on the same tools.
3. Import a codebase into components and classes.
4. GPU drawing, when a real diagram drops below 60 frames a second.
5. Signed installers and automatic updates.
