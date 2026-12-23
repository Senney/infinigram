# How this can grow into the real app

The prototype is a sound base for the app. Keep the model and the shell, move the drawing to the GPU when real diagrams need it, and add AI through the edit commands that already exist.

## Speed

Measured in the speed test (Menu, "Load a 100,000-box speed test"), flying between levels at 1280 by 800 on a Linux machine with no graphics card:

| Measure | Result |
| --- | --- |
| Boxes loaded | 102,051 in about 0.1 seconds |
| Time to issue one frame's drawing, typical | 0.5 ms |
| Same, slowest 5% | 1.2 ms or more |
| Frame rate | Steady 60 a second |

These figures count the app's own work, not the time the browser spends filling pixels. They were taken on one machine, so your screen may differ, above all at 4K.

It is fast because only what you can see gets drawn. A closed box skips everything inside it, so total size hardly matters. **What would slow it down is thousands of boxes on screen at once**, side by side at one level. That is the moment to move drawing to the GPU.

Known slow spots in big files: saving writes the whole file each time, and changing any arrow re-indexes all of them.

## Desktop shell

| Option | For | Against |
| --- | --- | --- |
| **Electron** (chosen) | Same Chromium engine on Windows, Mac and Linux, so one set of drawing behaviour to test | Large download, more memory |
| Tauri | Small download, Rust core | Uses [each system's own web view](https://v2.tauri.app/reference/webview-versions/): Chromium on Windows, WebKit on Mac and Linux, with the Linux version set by the distribution. One team's [six-month report](https://hackernoon.com/six-months-with-tauri-the-benefits-and-the-bill) put most of its broken-window reports down to the Linux web view and graphics stack |
| Fully native, in Rust | Highest ceiling | Text editing, menus and panels all have to be built. The leading 2D library, Vello, [calls itself alpha](https://docs.rs/crate/vello/0.12.1) |

The page knows nothing about Electron beyond six small functions in `desktop/preload.js`, so switching later is cheap.

## Letting models work on diagrams (MCP)

Pictures are a poor way for a model to understand a diagram, and coordinates are a poor way for it to draw one. The nested model solves both: a diagram is an outline of named, typed boxes and the arrows between them, and a model can read that outline one level at a time, just as a person zooms.

### Tools to offer

| Tool | What it does |
| --- | --- |
| `outline(box, depth)` | Names, types and arrows below a box, to a chosen depth. The model "zooms" by asking for more |
| `find(text, type)` | Finds boxes and returns their full path, such as `Online shop / Orders service / Checkout` |
| `read(box)` | Everything about one box, including its code and all arrows in and out |
| `picture(box)` | An image of one level, to check that a layout looks right |
| `change(edits)` | A batch of add, set, move, delete and connect. All of it applies or none does |
| `show(box)` | Flies the person's view to a box, so a model can point at things |

`change` maps directly onto `Diagram.apply()` in `model.js`. It already refuses bad batches whole, and returns what is needed to undo them.

### Three rules that make it usable

1. **Models say what goes where, not at which pixel.** "Put Cache in Orders service, next to Checkout." The app does the layout. This needs an automatic layout step, which is the main missing piece.
2. **Model edits arrive as proposals.** Show them as ghosted boxes, with accept and reject. An accepted batch is one undo step.
3. **Text inside a diagram is data.** A diagram from someone else could contain instructions aimed at a model, so what a model reads must not be able to trigger edits without the person agreeing.

### Connecting it

The current MCP specification (2026-07-28) has [two standard transports](https://modelcontextprotocol.io/specification/latest/basic/transports). Start with stdio: a small program that the AI client launches, which talks to the running app. Streamable HTTP can follow. A local HTTP server [must check the Origin header and should listen only on this computer](https://modelcontextprotocol.io/specification/latest/basic/transports/streamable-http).

## Any model provider

Put one narrow interface between the app and the model: send messages and tool definitions, get back text and tool calls. Each provider gets a small adapter, plus one for local servers that take a custom address. The in-app assistant should use **the same tools as MCP**, so there is one set to build and test. Keys belong in the system's keychain, never in a diagram file.

## Suggested order

1. Use the prototype on a real system of yours, and note what gets in the way.
2. Automatic layout, since both people and models need it.
3. Import: read a database schema into an ERD, or a codebase into classes.
4. MCP server with the read-only tools, then `change` with proposals.
5. In-app assistant on the same tools.
6. GPU drawing, when a real diagram drops below 60 frames a second.
7. Signed installers and updates.
