# How it is built, and how it can grow

The app is a set of Rust crates. Each one knows only about those above it in this list, so the diagram knows nothing about drawing, and nothing but `app` knows there is a window.

| Crate | What it holds |
| --- | --- |
| `core` | The diagram, its file format, every change to it and undo. Types and shapes, links, arrow paths, keeping arrows apart, layout, tidy, SQL, icon imports, and what AI apps can read and suggest |
| `draw` | The few things that can be drawn (the `Surface` trait), and SVG output |
| `scene` | The camera and flying, colours, working out and drawing what a camera sees, and what is under the pointer |
| `gpu` | A `Surface` on the graphics card, also without a window |
| `editor` | What presses, keys and commands do, the data for the panels, and suggested changes. It is fed input and time, and needs no window |
| `desk` | The computer: files and settings, crash recovery, one running copy, updates, exports, and the MCP server |
| `app` | The window, menus, panels and dialogs (`egui`), and passing input to the editor |
| `page` | The page inside an HTML export: `scene` on a browser canvas, compiled to WebAssembly |
| `fuzz` | A program that looks for mistakes in drawing by trying random diagrams, views and shapes. Not part of the app |

Rules that keep it fast and testable:

1. **No globals.** A view is a value that holds the camera, window size, selection and marks. Drawing takes a view and a diagram.
2. **Boxes sit in one list and point at each other by number**, not by reference or by text id. Text ids are only for files, AI apps and undo steps.
3. **Coordinates are 64-bit and relative to a nearby box**, so depth has no limit. They become 32-bit only after they are cut to the screen.
4. **The app runs without a window.** Every feature can be tested by feeding it input and looking at the result.
5. **Work is not done twice.** Arrow paths are kept while the view only slides, and text widths are kept for each text.

## Adding a type of box or a shape

`crates/core/src/kinds.rs` has one entry for each type of box: what it holds, when it opens, its size and its colours. `crates/core/src/shapes.rs` has one for each shape: its outline, where arrows meet it, and where its name goes. Everything else asks them, so no other code should compare a box's type or shape with a name. Add its name to the list in `crates/core/src/model/data.rs`, give it an entry, and add a row in `crates/core/src/library.rs`, and the panel, drawing, arrows, tidying and AI apps all know it. `crates/editor/tests/boxes.rs` records how each one looks and behaves (`UPDATE=1`, see `recordings/README.md`).

A type or shape that is not known, from a file of a later version, is drawn as a plain box and saved as it was.

## From a diagram to a picture

1. **Working it out.** `crates/scene/src/layout.rs` takes a scene: a diagram, where it is seen from, what is selected and which suggested changes to point out. It gives back every box on screen, how far open it is, the path of each arrow and the place of each label. It draws nothing and needs only a way to measure text.
2. **Drawing it.** `crates/scene/src/paint.rs` draws that result on a `Surface` and decides nothing about where things go. The window (`gpu`), SVG export (`draw`), PNG export and pictures for AI apps (`gpu` without a window) and exported pages (the browser's canvas) differ only in the surface.

Clicks on arrows and the dots for steering read the layout of the last frame, so they always agree with what is on screen.

On the graphics card, nearly everything is a rounded box, a straight line or a short text, sent as one small record each. Icons and outlines up to 384 pixels are kept as small pictures, and larger ones are cut into triangles. While the view moves, letters are drawn from the nearest stored size and scaled. When it comes to rest they are drawn once at their exact size.

## Adding something to do on the canvas

Each kind of drag is one variant of `Gesture` in `crates/editor/src/gesture.rs`: panning, framing, moving, resizing, steering, drawing, inking, linking and writing. It says what happens on each move, at the end and when it is called off, and what to draw meanwhile. `start` in `crates/editor/src/input.rs` says which one a press starts, by tool and by what is under the pointer. Nothing else needs to know about it.

A gesture that changes what is there shows the change with `Store::preview`, which changes the diagram without a step to undo and returns the changes that take it back. At the end it makes the change for good, as one step.

Add the gesture to `recordings/tests/gestures.json` as `{name, steps}`, and `UPDATE=1` records what it does.

## Looking for drawing mistakes

`cargo run --profile fuzz -p infinigram-fuzz -- --minutes 5 --from 1000` makes random diagrams, moves around in them and changes them, and also draws random shapes. It has no right picture to compare with, so it checks what always has to be true (`crates/fuzz/src/check.rs`):

- Nothing panics, and every number is sound.
- A picture is the same when drawn again, with kept work or without, and however the camera is held.
- It looks alike small and large, at rest and moving, and as another renderer draws the exported SVG.
- Arrows run level and upright and end at their boxes. Words stay in their box.

Each mistake is cut down to the smallest case that still shows it, and saved in `target/fuzz` with a picture. The number of a case makes the same case again. `-- FILE` tries a saved one. After fixing it, move the file to `crates/fuzz/cases/`: every test run tries those again, and a few random ones.

## Speed

Measured on a 4-core Linux machine without a graphics card, at 1280 by 800. CPU time is the work up to handing the frame to the graphics card. The column "0.4" is the Electron version that this replaced.

| Measure | Now | Target | 0.4 |
| --- | --- | --- | --- |
| Start until the first full frame, warm | 160 to 175 ms | under 150 ms | about 300 ms |
| Memory with the sample open | about 155 MB, in one process | under 120 MB without the graphics driver's own | about 410 MB, in 6 processes |
| Installer, Windows | about 8 MB | under 25 MB | about 117 MB |
| 10,000 boxes with arrows on screen, while zooming | about 6.5 ms a frame | under 8 ms | 120 ms |
| 102,051-box test, flying between levels, a frame | 0.1 ms typical, 0.5 ms slowest 5% | under 1 ms typical, 2 ms slowest 5% | 1.0 ms typical, 1.9 ms slowest 5% |
| Nothing moving | no frames drawn | no frames drawn | |

Start time and memory miss their targets on this machine, where the graphics driver is software and its share is large. They have not been measured on a computer with a graphics card.

It is fast because only what can be seen is drawn. A closed box skips everything inside it, so the total size hardly matters. Arrows and labels find their neighbours by looking them up by place, instead of comparing each one with every other.

`cargo run --release -p infinigram-scene --example bench` measures frames; with `lines` it fails when a case misses its target. `cargo test --release -p infinigram-app --test ui_perf -- --ignored --nocapture` measures the panels.

Known slow spots in big files: saving, and the recovery copy, write the whole file each time.

## The HTML export

An exported file is one page with no links to anywhere: the diagram as JSON, the fonts and icons it uses, a little JavaScript, and `scene` compiled to WebAssembly, which draws through the browser's own canvas. So a page looks and moves like the editor, and holds no editing code. Its content security policy allows only its own script and never a connection.

`node crates/page/build.mjs` builds the parts into `crates/page/dist/`, from `crates/page/src/` and `crates/page/web/`. The app holds them inside itself, so build the page before the app. `crates/page/tests/page.mjs` opens exported pages in a real browser.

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

1. **Models say what goes where, not at which pixel.** `crates/core/src/propose.rs` finds a free spot near what a box belongs with, and falls back to the same layout code as the Tidy button. Lines are the exception: an arrow can be given a `path` of places to pass, each either a side of a box (`beside`, `side`) or `x` and `y`. They are worked out last, when every box has its place.
2. **Model edits arrive as suggestions.** They are worked out on a copy, which is shown in place of the diagram. Accepting applies the same changes as one undo step. If the person edits in the meantime, the suggestion is worked out again.
3. **Text inside a diagram is data.** The server tells models so, and no tool can change the diagram without the person pressing Accept.

### How it is connected

The AI app starts the program as `infinigram mcp` (`crates/desk/src/mcp.rs`) and talks to it over standard input and output. It handles both the 2026-07-28 protocol and the earlier ones. For each request the server opens a named pipe (Windows) or socket file (Mac, Linux) to the running app, whose address and one-time password are in `link.json` in the app's settings folder (`crates/desk/src/link.rs`). The editor answers it (`crates/editor/src/answer.rs`, with the texts from `crates/core/src/ask.rs`).

The line speaks as the Electron version's did, so someone who connected Claude to that version can still use it.

A running MCP server can stay for days, and a running program cannot be replaced, so the Windows installer renames it aside. `installer/UPDATES.md` has the details of installing and updating.

## Any model provider

Put one narrow interface between the app and the model: send messages and tool definitions, get back text and tool calls. Each provider gets a small adapter, plus one for local servers that take a custom address. An in-app assistant should use **the same tools as MCP**, so there is one set to build and test. Keys belong in the system's keychain, never in a diagram file.

## Suggested order

Done: automatic layout, reading a database schema, the MCP server, automatic updates, drawing on the graphics card.

1. Use it on a real system, and note what gets in the way.
2. An in-app assistant on the same tools.
3. Importing a codebase into components and classes.
4. Signed installers.
