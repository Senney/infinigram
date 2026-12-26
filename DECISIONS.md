# Decisions

Choices made while building the app, newest first. Each can be changed.

## The Rust version replaces the Electron one, 26 December 2026

The app was written anew in Rust, with the same features, texts, limits and numbers, to start faster, use far less memory and stay smooth with thousands of boxes on screen. It now is the app. The Electron and TypeScript code was removed; its last commits are named in `recordings/README.md`. Sections below that are older than this one were made for that app and still hold, except where marked.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Own renderer on the graphics card (`wgpu`) for the canvas** | Nearly everything drawn is a rounded box, a straight line or a short text. Each can go to the card as one small record. General vector libraries rework every outline each frame and were many times slower when tried | A large job |
| **`lyon` for other outlines, `cosmic-text` for text, `egui` for panels and dialogs, `winit`, `muda`, `rfd` and `arboard` for the window** | Finished, well-kept libraries. `egui` draws through the same graphics device and describes itself to screen readers | One part at a time. A toolkit that wants to own the window would make the canvas harder |
| **The MCP server is the app itself**, `infinigram mcp` | Claude Code no longer needs Node.js. The private line to the running app kept its form, so connections set up with the Electron version keep working | None needed |
| **HTML exports hold the same Rust code, compiled to WebAssembly**, drawing with the browser's canvas | One drawing engine, and a small file. The page's security rule has to allow WebAssembly. It still cannot go online | A second engine to keep the same |
| **While the view moves, letters are scaled from a stored size**, and drawn exactly once it rests | Continuous zoom changes the size of every text on every frame | In `crates/gpu` |
| **Recordings of what the app does are kept in `recordings/`** and the tests compare with them | They were made from the Electron version, so they showed that nothing was lost. They now belong to this code, and `UPDATE=1` saves them anew after a change that is meant | None needed |
| **The installed Electron version updates itself to this one**, under the same names, folders and `updates.json` | Nobody has to do anything, and recent files, unsaved work and update settings carry over. The theme and what scrolling does were kept inside Chromium and cannot be read, so they start at their defaults once | None needed |
| **Builds to try out keep to themselves**: without `INFINIGRAM_RELEASE=1` a build is a preview with its own name, folder and settings, and never updates itself | It can run beside the released app without mixing up unsaved work | `installer/flavour.mjs` |
| **On Windows the installer renames the old program aside** instead of deleting it | An AI app may keep it running as its MCP server, for days | `installer/windows.nsi` |
| **Version numbers go on from the Electron releases** | Installed copies only take higher versions of their own kind. The first dev version from this code is higher than every earlier one | None needed |
| **No Linux download**, as before | Nobody has asked for one. It builds from source | A package format and a job in the workflow |

## Stable and dev versions, 25 December 2026

Every merge to `main` is a dev version. A stable version is only made on purpose.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **The installed version decides which updates it gets.** Dev follows dev, stable follows stable, and neither ever moves to the other by itself | Nothing to set up. To switch, install the other kind once | A setting in the menu |
| **Dev versions look like `0.4.5-dev.1798192800000`**: the next patch, then the time of the run in milliseconds | It sorts after stable 0.4.4 and before 0.4.5, by the usual rules for version numbers. Running a build again keeps its version | In `installer/next-version.mjs` |
| **A stable version is made with "Run workflow" on GitHub**, choosing patch, minor or major | One explicit step, and no file to edit. It is built again from `main`, because the version is inside the app | In `.github/workflows/build.yml` |
| **Builds of `main` no longer wait for each other** | GitHub keeps only one waiting build, so a quick series of merges would have skipped some dev versions | One line in `.github/workflows/build.yml` |
| **Old dev versions stay on the Releases page** | Nothing is deleted without being asked. The app looks through up to 1,000 releases to find the last stable one | A clean-up step after publishing |

## Following lines from a box, 25 December 2026

Selecting a box colours the lines that run into it and out of it, and the outline lists them.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Inbound lines are blue, outbound ones keep the orange highlight** | The two are easy to tell apart, also with the common kinds of colour blindness. Databases have a dark fill, so lines there use the lighter dark-theme colours | `Hot` and `Inward` in `crates/scene/src/theme.rs`, and the panel colours |
| **Lines of everything inside the box count too.** Lines that stay inside it do not | Zoomed out, a line that joins a class deep in a service looks like a line of the service | In `crates/core/src/links.rs` |
| **The arrowheads decide the direction.** Two heads or none count as both ways, and are orange. Foreign keys run from the key to the table it points at | It matches what you see | In `crates/core/src/links.rs` |
| **The list sits below the outline**, and a button in the selection panel opens it | The outline is already the place to jump from. After a jump the list shows the links of the new box, so you can keep going or go back | In `crates/editor/src/panels.rs` |
| **Following a link to a column, field or method stops at the table or class around it** | One row filling the window says little. The row is selected | In `crates/editor/src/panels.rs` |

## Steering lines, 25 December 2026

A line can be given points that it has to pass, by hand or by Claude.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Select a line, then pull it anywhere.** Every pull adds a point | Nothing to learn first, and lines do not bend by accident while you pan | In `crates/scene/src/bend.rs` and `crates/editor/src/input.rs` |
| **Steered lines keep level and upright pieces**, with a corner where two points are not in line | They look like all the others, and can still be drawn side by side. A path with every corner given is drawn exactly like that | Slanted or curved lines would need changes in `crates/core/src/lanes.rs` too |
| **The app only picks the corners between points.** It does not add detours of its own to a steered line | You stay in control. The cost is that a steered line can pass behind a box that is moved into its way later | In `crates/core/src/steer.rs` |
| **A steered line keeps its place, and automatic ones make room.** Two steered along the same way still come apart | You chose the place. Lines on top of each other cannot be read | In `crates/core/src/lanes.rs` |
| **Points stay where they are when one box moves, and come along when both do** | The first keeps the way you chose, the second keeps the shape | In `crates/scene/src/bend.rs` |
| **Tidy makes the lines it affects automatic again**, and says so | The points made sense for the old places. One undo brings all of it back | In `crates/core/src/tidy.rs` |
| **Claude can give a side of a box or exact positions**, and is told when a line still passes behind a box | "Below Billing" needs no arithmetic and works for boxes that have no place yet. Positions give full control | In `crates/core/src/propose.rs` |

## Automatic updates, 24 December 2026

New releases on GitHub are found, downloaded in the background and installed when the app closes.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Installed when the app closes**, or straight away with "Restart now" | The next start is as fast as always, and work is never interrupted. After closing the app, Windows needs some seconds to install. Opening it again sooner opens the old version, and the update waits for the next time | In `crates/desk/src/update/` |
| **One small notice in the top bar**, only once the update is ready. It can be dismissed, and the update still installs | Failed checks and downloads stay silent unless asked for from the menu | In `crates/desk/src/update/notice.rs` |
| **The app now goes online for this one thing.** It asks GitHub for the newest release and downloads it. Nothing from a diagram is sent, but GitHub sees the internet address, as with any website. A switch in the menu turns it off | Updates cannot be found without asking | One line to make it off by default |
| **Own code for updating** | The usual libraries need a paid Apple certificate on a Mac | A certificate |
| **A download must match the checksum GitHub lists**, and come from this repository | Catches damaged files. It does not protect against someone who takes over the GitHub account; signing would | A signing key, or paid certificates |
| **Nothing is installed while the computer shuts down** | Being cut off half-way could damage the app. The update waits for the next time | None needed |
| **After three tries that did not work, the notice offers the download page instead** | It cannot get stuck in a loop | One number |
| **Linux and copies run from source only point to the download page** | They were not installed, so there is nothing to replace | A larger job |

On a Mac, the system could refuse to let an app without a paid certificate replace itself. The test runs on GitHub's Mac, but a personal Mac may be stricter. If so, the old version stays and the download page is offered.

## Interactive HTML export, 23 December 2026

Exports a diagram as one read-only HTML file.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **The whole diagram is exported**, opening zoomed out to fit | Zooming in is the point. It does mean that deep levels are shared too | Exporting only one box and what is inside it would be a small addition |
| **The page has its own small viewer, built from the same drawing and camera code** (now the Rust code, as above) | It looks and moves the same, and contains no editing code to get around. New drawing features appear in it by themselves | None needed |
| **The file forbids itself from going online**, with a content security policy that allows only its own script and its WebAssembly | A diagram can be opened anywhere without telling anyone, and text inside it can never run as code | One line in `crates/page/src/assemble.rs` |
| **Only the icons and pictures in use are included** | Smaller files, and imported pictures that were never placed stay private | In `crates/page/src/assemble.rs` |
| **Clicking something shows its details** in a card, including code that can be copied | Text on the canvas can be cut short and cannot be selected | In `crates/page/src/page.rs` |
| **Claude can export too**, without a save window. It can only write `.html` files on this computer, and only replaces earlier exports, when told to. Without a path, the file goes to Downloads. The app shows a message each time | The export was already asked for in the chat, so a second question gets in the way. Text hidden in a diagram could steer Claude, so the app limits what it can write | In `crates/desk/src/export/place.rs` |
| **Read-only is not protection.** The diagram is readable inside the file | Anyone who can view it can also copy it | Hiding parts would have to happen before exporting |

A small diagram takes about 430 KB, mostly the code and the fonts.

## Releases on GitHub, 22 December 2026

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Diagram files end in `.izd`**, and inside are plain JSON | Double-clicking opens the app. Good for Git, and to give to a model | Hard now that others have files |
| **Every push to `main` publishes a release** (since 25 December a dev version), once its tests pass. Pushes to other branches only run the tests on Linux | The newest code is always ready to download | In `.github/workflows/build.yml` and `installer/next-version.mjs` |
| **A build that GitHub had no machine for starts again by itself**, up to 11 times. Every second try uses an Intel Mac | GitHub gives up after 15 minutes when Macs are scarce. Builds that fail their tests, or that someone cancels, are not retried | In `.github/workflows/retry.yml` |
| **One Mac download for Apple and Intel chips** | Nobody has to know which chip they have. It is about twice the size | `installer/build.mjs` |
| **Not signed with paid certificates.** The Mac app has a free "ad-hoc" signature | Without any signature, a Mac with an Apple chip refuses to run it. People still get a warning the first time | Certificates from Apple and a Windows certificate seller, then a small change |
| **A packaged app is published only if it passes the tests** on its own system | Some faults only show in the installed app | None needed |
| **Windows and Mac do not wait for each other** (changed 24 December). The first one done creates the release, and the other adds its file | Macs can be scarce on GitHub. The cost is that a release can have a file for one system only, for a while, or for good if the other build fails. The app skips a version that has no file for its system | In `installer/publish.sh` |

## Claude can read and suggest, 22 December 2026

Adds MCP, for Claude Code and Claude Desktop.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Claude suggests, you accept.** A suggestion is one set: accept or reject all of it. One undo takes it back | You stay in charge of the diagram, and text hidden in a diagram from someone else cannot trick Claude into changing yours | An "accept without asking" switch would be small, but removes that protection |
| **Suggestions appear on the diagram straight away**, unless you are dragging, typing or have a window open. You can look around but not edit until you accept, reject or press Hide | You see exactly what you would get | Easy |
| **Claude never gives positions for boxes** (since then, it can for lines). It says what goes where, and the app finds a spot. Only a full box gets rearranged | Models are poor at coordinates | In `crates/core/src/propose.rs` |
| **It works on the diagram that is open in the app**, not on files | No clashes between two copies, and you can watch | A larger job |
| **On by default, with a switch** in Menu, then Connect Claude | Nothing is sent anywhere until you add the app to Claude yourself. After that, what Claude reads goes to Anthropic | One line |
| **A private line on this computer, not a network port** | Web pages and other computers cannot reach it. The password file is readable by your account only | None needed |
| **The app itself still never goes online** (since then it does look for updates) | Only Claude does | None needed |
| **An extension file for Claude Desktop, one command for Claude Code** | Both start the app's own program (changed with the Rust version: Claude Code needed Node.js before) | None needed |

**Not built:** opening or saving files from Claude, drawing by hand or adding pictures from Claude, accepting part of a suggestion, and an assistant inside the app.

## Files, layout and arrows, 22 December 2026

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Nothing goes online** (since then, only the check for updates does) | Architecture diagrams are sensitive | One line |
| **The app never overwrites your file until you save.** Unsaved work is kept separately | A crash loses nothing, and a stray edit cannot damage a saved file | Easy to add automatic saving |
| **Tidy only works on the level you are looking at** | Rearranging levels you cannot see would be a nasty surprise. It is one undo step | Easy |
| **Tidy folds long chains into rows that run back and forth** | One long line would be too small to read. The cost is that some arrows point left | In `crates/core/src/layout.rs` |
| **Database import reads SQL text, not a live database** | No passwords or connections to manage. Every database can export its schema as SQL | A larger job |
| **Imported foreign keys join column to column** | Zoomed out the arrow joins the tables. Zoomed in it lands on the exact column | In `crates/core/src/sql.rs` |
| **Tables and classes open sooner than other boxes** | Their columns are the point of an ERD | Two numbers in `crates/core/src/kinds.rs` |
| **Arrows go around boxes** when a clear way exists | Before, they passed behind | In `crates/core/src/routes.rs` |
| **Arrows that share a way run side by side**, like lines on a transit map | They used to lie on top of each other. The space between them grows as you zoom in, up to room for a label on each. Lines are put in the order that crosses least. Where boxes leave little room they sit closer | In `crates/core/src/lanes.rs` and `crates/scene/src/layout.rs` |
| **A label never covers another label or a line beside its own** | It moves along its arrow to a clear place, and reads from bottom to top between upright lines. If there is no clear place it waits until you zoom in, or select the arrow | In `crates/scene/src/layout.rs` |
| **Tests stay out of the way:** they never open a window, take focus or show a message box | They run while people work. The installed app has `--hidden`, which draws off screen | None needed |

**Not built:** importing code into classes, PDF export, editing with other people, a hand-drawn style.

## Version 0.1, the prototype

21 December 2026. Where these differ from the list above, the list above is current.

### Worth a look

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Scroll zooms.** Drag pans | Zooming is the point of the app. Excalidraw's scroll pans instead | Already a switch in Menu |
| **Clean lines, not a hand-drawn look** | Small text and dense tables stay readable at every depth. What Excalidraw does well here is flexibility and icons, not the sketchy style | An added "sketchy" switch, in the drawing code only |
| **Everything is a box that can hold more boxes** | One rule covers services, classes, tables and columns, and gives endless depth | This is the foundation, so it is costly to change later |
| **Types suggest, they never restrict.** A box drawn in a service starts as a component, in a component as a class, and so on | Quick for the common case, and you can still put anything anywhere | Easy |

The choice of Electron for the desktop no longer holds: see the top.

### Zooming

- **Boxes open when they are big enough to read.** The title moves to the top, then the contents fade in.
- **The inside of each box has its own coordinates.** That is what lets the zoom go on without the blur or jitter that very large zoom levels normally cause. Tested to 120 levels.
- **Arrows follow you in.** An arrow can point at a class deep inside a service. Zoomed out, it points at the service. As you zoom in, its end slides to the class.
- **Arrows pass behind other boxes**, so they never cover contents. The cost is that part of an arrow can be hidden.
- **Long jumps go in stages**, so they stay smooth across many levels.
- **You cannot zoom out past the outermost box yet.** "Wrap in a box" is the way to add a level above things.

### Drawing

- **Closed boxes move when dragged. Open boxes pan** until you select them. Otherwise zooming around would keep moving things by accident.
- **Dropping a box inside another open box moves it there**, at the same size on screen.
- **Resizing scales what is inside**, and a box cannot be made shorter than its contents.
- **Arrows must join two boxes.** Loose lines can be drawn with the pen. Free arrows are not built.
- **Arrows route themselves** around boxes (changed in 0.2).
- **Colours are a fixed set of seven**, because each needs a light and a dark version.

### Shapes and icons

- **The preloaded shapes are vendor-neutral**: people and apps, compute, data, messaging, network, security, and code.
- **Icons are from Lucide**: about 2,200, free to use, one consistent style.
- **You can add SVGs, pictures and Excalidraw libraries.** Excalidraw items arrive as single pictures with clean lines, not as editable parts. Pictures embedded in an Excalidraw library are skipped.
- **Your own icons are saved inside the diagram file**, so a shared file is complete. A new diagram starts with the icons from the one you had open.

### Files

- **Diagrams are plain JSON.** Easy to read, compare in Git, and give to a model.
- **The app keeps a copy of your last diagram on this device** between sessions. Diagrams over 20,000 boxes are not copied, so save those yourself.
- **Picture export is of the current view**, as PNG or SVG (added later). PDF is not built.
