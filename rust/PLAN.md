# Rewriting Infinigram in Rust

The goal is the same product, with the same features and feel, that starts faster, uses far less memory and stays smooth with thousands of boxes on screen. The TypeScript app stays in place, and stays the released one, until the Rust app passes every check in "When it can replace the current app".

The reference is the TypeScript app at commit `9f28b40`. Later changes on `main` are brought in by making the recordings again (see "Proving it is the same").

## Where today's app stands

Measured on 25 December 2026 on a 4-core Linux machine without a graphics card, at 1280 by 800. Script time is the work the app does for one frame, before pixels are filled.

| Measure | Today |
| --- | --- |
| Start until usable, desktop app, warm | about 300 ms |
| Memory with the sample open | about 410 MB in 6 processes |
| Windows single-file download | 111 MB |
| 102,051-box test, flying between levels, script time | 1.0 ms typical, 1.9 ms slowest 5% |
| 1,000 boxes on screen, with arrows | 4 ms |
| 3,000 boxes on screen, with arrows | 11 ms script, 31 ms a frame |
| 10,000 boxes on screen, with arrows | 120 ms script, 132 ms a frame |

So normal use is already quick, because a closed box skips everything in it. What a rewrite can win is start time, memory, download size and crowded levels. The jump from 9 ms to 120 ms when arrows are added to 10,000 boxes comes from the method, not the language: each arrow and label is compared with every other one. Rust alone would not fix that, so the plan replaces those comparisons with lookups by place.

## Targets

On the same machine, with the release build. CPU time covers everything up to handing the frame to the graphics card.

| Measure | Target |
| --- | --- |
| Start until the first full frame, warm | under 150 ms |
| Memory with the sample open, without the graphics driver's own | under 120 MB |
| Installer | under 25 MB |
| 102,051-box test, CPU time per frame | under 1 ms typical, 2 ms slowest 5% |
| 10,000 boxes on screen, with arrows | under 8 ms |
| Nothing moving | no frames drawn |

## Main choices

| Choice | Why | What else was looked at |
| --- | --- | --- |
| **Own GPU renderer on `wgpu` for the canvas** | Nearly everything drawn is a rounded box, a straight line or a short text. Those can go to the graphics card as one small record each. Filling the list for 10,000 labelled boxes took 1.3 ms | `vello_gpu` 0.5 took 180 ms of CPU work for the same boxes, and `vello_cpu` 0.5 took 86 ms plus 26 ms to fill pixels. Both are general vector libraries that rework every outline each frame. Their glyph cache is marked experimental |
| **`lyon` for the rest**: icons, pen drawings, hexagons and other outlines | Finished, stable library. The triangles are kept, so an icon is worked out once per size step | Writing our own |
| **`cosmic-text` for text** | Shaping, fallback to system fonts for other scripts, and emoji. We add our own store of drawn letters on the graphics card | `parley` is equally good, but brings more parts we do not need |
| **`egui` for panels, menus and dialogs** | Mature, draws through the same `wgpu` device, handles typing with input methods, and describes itself to screen readers. It can be styled to match today's flat look | `iced`, `gpui`, `slint` and `xilem` want to own the window and its drawing. That makes a custom canvas harder, and a later move costlier |
| **`winit` for the window, `muda` for the menu bar, `rfd` for file windows, `arboard` for the clipboard** | The usual, well-kept parts | None |
| **The MCP server is the app itself**, started as `infinigram mcp` | Claude Code no longer needs Node.js. The private line to the running app keeps its format, so connections set up with today's version keep working | A second program |
| **An HTML export holds the same Rust code, compiled to WebAssembly**, drawing through the browser's own canvas | One drawing engine for the editor and for exported pages. Only the thin layer that starts it and passes on input is JavaScript. Measured: diagram code and all icons take 0.2 MB compressed | The GPU renderer in the page: 1.6 MB compressed before any page code, and it needs WebGL. Keeping the TypeScript page: small, but two drawing engines to keep the same |

### Letters and zooming

Continuous zoom changes the size of every text on every frame, which is the worst case for a store of ready-drawn letters. While the view moves, letters are drawn from the nearest stored size and scaled by the graphics card. When it comes to rest they are drawn once at their exact size. Letters taller than about 100 pixels are drawn as outlines.

## Parts

| Crate | What it holds | From |
| --- | --- | --- |
| `core` | Diagram, types and shapes, changes and undo, links, arrow paths, keeping arrows apart, layout, tidy, SQL, what AI apps can read and suggest, icon imports | `model`, `store`, `links`, `routes`, `lanes`, `steer`, `layout`, `tidy`, `sql`, `ask`, `propose`, `library`, `kinds`, `shapes`, `convert`, part of `edit` |
| `draw` | The small set of things that can be drawn, and SVG output | `svg` |
| `scene` | Camera, flying, what is under the pointer, colours, and drawing a diagram | `camera`, `where`, `arrows`, `geometry`, `theme`, `paint`, `bend` |
| `gpu` | `draw` on the graphics card, and pictures without a window | new |
| `app` | Window, panels, mouse and keys, files, export, MCP, updates | the rest of `src`, `electron`, `mcp` |
| `page` | The exported page: `scene` on a browser canvas, compiled to WebAssembly | `viewer`, `page` |

Rules that keep it fast and testable:

1. **No globals.** A view is a value holding the camera, window size, selection and marks. Drawing takes a view and a diagram.
2. **Boxes sit in one list and point at each other by number**, not by reference or by text id. Text ids are only for files, AI apps and undo steps.
3. **Coordinates are 64-bit and relative to a nearby box**, as today, so depth has no limit. They become 32-bit only after they are cut to the screen.
4. **The app runs without a window.** Every feature can be tested by feeding it input and looking at the result. Tests never open a window or take focus.
5. **Work is not done twice.** Arrow paths are kept while the view only slides, and text widths are kept per text.

## Proving it is the same

The current app is used as the reference. `reference/` holds a script that runs its real code and records the results:

- **Calculations:** thousands of made-up inputs and their results for arrow paths, lanes, steering, layout, tidy, SQL, finding, reading and suggesting. Rust has to give the same numbers, to within 1e-6.
- **Drawing:** the SVG of many views (levels, depths, themes, selections, suggestions, all shapes and arrow ends). Rust has to give the same elements in the same order, with positions to within 0.5 pixel.
- **Changes:** series of edits, each with the diagram after it, after undo and after redo.
- **Behaviour:** each of the checks in `test/ui.mjs`, `desktop.mjs` and `mcp.mjs` gets a counterpart that drives the Rust app. The MCP one is the same script, run against the new program.

## What has to be there

- **Canvas:** wheel zoom at the pointer, trackpad pinch and pan, touch, drag to pan, flying, stepping out, unlimited depth, contents fading in, "Fit", zoom level, breadcrumbs, reduced motion.
- **Drawing:** all 19 kinds, 7 shapes, icons, pictures, code, notes, text, pen drawings, empty hints, groups, 7 colours, light and dark, following the system.
- **Arrows:** paths around boxes, side by side, crow's feet and other ends, dashes, labels that find room, dashed ends into closed boxes, steering with dots and guides, inbound and outbound colours.
- **Editing:** move, box, arrow, text and pen tools, dragging into and out of boxes, snapping, resizing, pulling arrows out of dots, renaming in place, select several, copy, cut and paste at any depth, duplicate, wrap and unwrap, align and spread, order, nudge, tidy, a level above, undo and redo.
- **Panels:** shapes with search and drag, 2,199 icons, your own icons, Excalidraw libraries, outline, links, properties, find, right-click menu, shortcuts, tour, start window, notices, narrow windows.
- **Files:** `.izd` and files from 0.1, recent files, unsaved work kept after a crash, warning when another program changed the file, opening by double-click and by dropping, one running copy, SQL import, SVG, PNG and HTML export.
- **AI apps:** all 8 tools, suggestions shown in place with marks, accept, reject, hide and next, Connect Claude window, extension file for Claude Desktop.
- **Updates:** stable and dev versions, checksum, install on close, restart now, three tries, the switch, the notice. An installed Electron version has to be able to update itself to the Rust one.

## Stages

Each task is done by one Sonnet agent, at the effort shown. Every task ends with its recordings or tests passing and `cargo clippy` clean, and is reviewed before the next stage begins.

| Stage | Tasks |
| --- | --- |
| **1. Ground** | Recordings from the current app (high). Diagram, changes, file format, library and links (high). GPU renderer with text, clipping, pictures and windowless output (high) |
| **2. Thinking and drawing** | Arrow paths, lanes and steering, with lookups by place (high). Layout, including the parts of dagre in use, and tidy (high). SQL, AI reading and suggesting, icon imports (medium). Camera, geometry, colours and drawing, with SVG (high) |
| **3. The app** | Window, pointer, keys and editing commands (high). Panels, dialogs and look (high). Files, sessions, exports, menu bar and one running copy (medium). MCP server, private line and suggestions (medium). Updates (medium). HTML export in WebAssembly (medium) |
| **4. Finish** | Comparing the two apps feature by feature and fixing differences (high). Speed against the targets (high). Installers and GitHub Actions (medium) |

## When it can replace the current app

1. Every recording and test passes on Linux, Windows and Mac.
2. The targets above are met, or a miss is written down here with its reason.
3. A screenshot of each panel and dialog has been compared with today's, in light and dark.
4. An installed Electron version has updated itself to it on Windows and Mac.
5. A person has used it for real work and agrees.

Then one pull request makes it the released app and removes the Electron parts.

## Risks

| Risk | What is done about it |
| --- | --- |
| Panels made with `egui` never look exactly like web ones | Same fonts, colours, sizes and spacing, and screenshots side by side. Small differences in how text is smoothed will remain |
| Computers without a usable graphics driver | Windows has a built-in software one, and Linux has Mesa. If nothing works, the app says so in plain words |
| Other scripts in panels: `egui` does not look for system fonts by itself | The app loads a system font when such text first appears |
| Small text looks softer than in Chromium | Letters are drawn at their exact size at rest |
| The TypeScript app keeps changing meanwhile | The reference is fixed. New behaviour comes in by recording again, once per stage |
| Light or dark, and what scrolling does, were kept inside Chromium and cannot be read | They start at their defaults once. Recent files, unsaved work and update settings carry over |

Decisions made along the way go in `DECISIONS.md` in this folder.
