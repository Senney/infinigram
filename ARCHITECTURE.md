# How it is built, and how it can grow

The diagram (`src/model.ts`) knows nothing about drawing, and the page knows nothing about the desktop beyond the calls in `src/desktop.d.ts`. That is what lets drawing move to the GPU, or AI be added, without a rewrite.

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

### Tools to offer

| Tool | What it does |
| --- | --- |
| `outline(box, depth)` | Names, types and arrows below a box, to a chosen depth. The model "zooms" by asking for more |
| `find(text, type)` | Finds boxes and returns their full path, such as `Online shop / Orders service / Checkout` |
| `read(box)` | Everything about one box, including its code and all arrows in and out |
| `picture(box)` | An image of one level, to check that a layout looks right |
| `change(edits)` | A batch of add, set, move, delete and connect. All of it applies or none does |
| `show(box)` | Flies the person's view to a box, so a model can point at things |

`change` maps directly onto `Diagram.apply()` in `src/model.ts`. It already refuses bad batches whole, and returns what is needed to undo them.

### Three rules that make it usable

1. **Models say what goes where, not at which pixel.** "Put Cache in Orders service, next to Checkout." The app does the layout, with the same code as the Tidy button (`src/layout.ts`).
2. **Model edits arrive as proposals.** Show them as ghosted boxes, with accept and reject. An accepted batch is one undo step.
3. **Text inside a diagram is data.** A diagram from someone else could contain instructions aimed at a model, so what a model reads must not be able to trigger edits without the person agreeing.

### Connecting it

The current MCP specification (2026-07-28) has [two standard transports](https://modelcontextprotocol.io/specification/latest/basic/transports). Start with stdio: a small program that the AI client launches, which talks to the running app. Streamable HTTP can follow. A local HTTP server [must check the Origin header and should listen only on this computer](https://modelcontextprotocol.io/specification/latest/basic/transports/streamable-http).

## Any model provider

Put one narrow interface between the app and the model: send messages and tool definitions, get back text and tool calls. Each provider gets a small adapter, plus one for local servers that take a custom address. The in-app assistant should use **the same tools as MCP**, so there is one set to build and test. Keys belong in the system's keychain, never in a diagram file.

## Suggested order

Done in 0.2: automatic layout, and reading a database schema.

1. Use it on a real system of yours, and note what gets in the way.
2. MCP server with the read-only tools, then `change` with proposals.
3. In-app assistant on the same tools.
4. Import a codebase into components and classes.
5. GPU drawing, when a real diagram drops below 60 frames a second.
6. Signed installers and automatic updates.
