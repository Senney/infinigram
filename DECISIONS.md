# Decisions

Choices made while building the app, newest first. Each can be changed.

## Types and shapes in one place, and tests for how things look, 25 December 2026

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Each type of box and each shape is one entry in a table**, `kinds.ts` and `shapes.ts` | The checks were spread over 15 files, and it was easy to miss one: arrows stopped short of slanted boxes because one list did not have that shape | Add a property to the entry, not a check on the name |
| **A type or shape that is not known is drawn as a plain box** | A file from a later version still opens | `kindOf` and `shapeOf` |
| **What is drawn is tested twice**: as recorded drawing steps, and as pictures of the canvas | The steps catch half a pixel and say what moved. The pictures cover the canvas itself and what is selected, and can be looked at | `test/looks.mjs`, `test/pictures.mjs` |
| **A picture may differ by a pixel in place, and in 12 pixels** | Machines smooth edges a little differently | `ALLOWED` in `test/pictures.mjs` |

## Following lines from a box, 25 December 2026

Selecting a box colours the lines that run into it and out of it, and the outline lists them.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Inbound lines are blue, outbound ones keep the orange highlight** | The two are easy to tell apart, also with the common kinds of colour blindness. Databases have a dark fill, so lines there use the lighter dark-theme colours | `hot` and `inward` in `theme.ts` and `style.css` |
| **Lines of everything inside the box count too.** Lines that stay inside it do not | Zoomed out, a line that joins a class deep in a service looks like a line of the service | In `links.ts` |
| **The arrowheads decide the direction.** Two heads or none count as both ways, and are orange. Foreign keys run from the key to the table it points at | It matches what you see | In `links.ts` |
| **The list sits below the outline**, and a button in the selection panel opens it | The outline is already the place to jump from. After a jump the list shows the links of the new box, so you can keep going or go back | In `browse.ts` |
| **Following a link to a column, field or method stops at the table or class around it** | One row filling the window says little. The row is selected | In `browse.ts` |

## Steering lines, 25 December 2026

A line can be given points that it has to pass, by hand or by Claude.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Select a line, then pull it anywhere.** Every pull adds a point | Nothing to learn first, and lines do not bend by accident while you pan | In `bend.ts` and `pointer.ts` |
| **Steered lines keep level and upright pieces**, with a corner where two points are not in line | They look like all the others, and can still be drawn side by side. A path with every corner given is drawn exactly like that | Slanted or curved lines would need changes in `lanes.ts` too |
| **The app only picks the corners between points.** It does not add detours of its own to a steered line | You stay in control. The cost is that a steered line can pass behind a box that is moved into its way later | In `steer.ts` |
| **A steered line keeps its place, and automatic ones make room.** Two steered along the same way still come apart | You chose the place. Lines on top of each other cannot be read | In `lanes.ts` |
| **Points stay where they are when one box moves, and come along when both do** | The first keeps the way you chose, the second keeps the shape | In `bend.ts` |
| **Tidy makes the lines it affects automatic again**, and says so | The points made sense for the old places. One undo brings all of it back | In `tidy.ts` |
| **Claude can give a side of a box or exact positions**, and is told when a line still passes behind a box | "Below Billing" needs no arithmetic and works for boxes that have no place yet. Positions give full control | In `propose.ts` |

## Stable and dev versions, 25 December 2026

Every merge to `main` is a dev version. A stable version is only made on purpose.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **The installed version decides which updates it gets.** Dev follows dev, stable follows stable, and neither ever moves to the other by itself | Nothing to set up. To switch, install the other kind once | A setting in the menu |
| **Dev versions look like `0.4.5-dev.1798192800000`**: the next patch, then the time of the push in milliseconds | It sorts after stable 0.4.4 and before 0.4.5, by the usual rules for version numbers. Running a build again keeps its version | In `build/next-version.ts` |
| **A stable version is made with "Run workflow" on GitHub**, choosing patch, minor or major | One explicit step, and no file to edit. It is built again from `main`, because the version is inside the app | In `.github/workflows/build.yml` |
| **Builds of `main` no longer wait for each other** | GitHub keeps only one waiting build, so a quick series of merges would have skipped some dev versions | One line in `.github/workflows/build.yml` |
| **Old dev versions stay on the Releases page** | Nothing is deleted without being asked. The app looks through up to 1,000 releases to find the last stable one | A clean-up step after publishing |

## Automatic updates, 24 December 2026

New releases on GitHub are found, downloaded in the background and installed when the app closes.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Installed when the app closes**, or straight away with "Restart now" | The next start is as fast as always, and work is never interrupted. After closing the app, Windows needs some seconds to install. Opening it again sooner opens the old version, and the update waits for the next time | In `electron/update.ts` |
| **One small notice in the top bar**, only once the update is ready. It can be dismissed, and the update still installs | Failed checks and downloads stay silent unless asked for from the menu | In `src/update.ts` |
| **The app now goes online for this one thing.** It asks GitHub for the newest release and downloads it. Nothing from a diagram is sent, but GitHub sees the internet address, as with any website. A switch in the menu turns it off | Updates cannot be found without asking | One line to make it off by default |
| **Own code instead of electron-updater** | That library needs a paid Apple certificate on a Mac, and electron-builder's own Windows installer, which this project does not use | A certificate and a different installer |
| **A download must match the checksum GitHub lists**, and come from this repository | Catches damaged files. It does not protect against someone who takes over the GitHub account; signing would | A signing key, or paid certificates |
| **Nothing is installed while the computer shuts down** | Being cut off half-way could damage the app. The update waits for the next time | None needed |
| **After three tries that did not work, the notice offers the download page instead** | It cannot get stuck in a loop | One number |
| **The single-file Windows version, Linux, and copies run from source only point to the download page** | They were not installed, so there is nothing to replace | A larger job |

On a Mac, the system could refuse to let an app without a paid certificate replace itself. The test on GitHub's Mac passes, but a personal Mac may be stricter. If so, the old version stays and the download page is offered.

## Interactive HTML export, 23 December 2026

Exports a diagram as one read-only HTML file.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **The whole diagram is exported**, opening zoomed out to fit | Zooming in is the point. It does mean that deep levels are shared too | Exporting only one box and what is inside it would be a small addition |
| **The page has its own small viewer, built from the same drawing and camera code** | It looks and moves the same, and contains no editing code to get around. New drawing features appear in it by themselves | None needed |
| **The file forbids itself from going online**, with a content security policy that allows only its own script | A diagram can be opened anywhere without telling anyone, and text inside it can never run as code | One line in `page.ts` |
| **Only the icons and pictures in use are included** | Smaller files, and imported pictures that were never placed stay private | In `page.ts` |
| **Clicking something shows its details** in a card, including code that can be copied | Text on the canvas can be cut short and cannot be selected | In `src/viewer/main.ts` |
| **Claude can export too**, without a save window. It can only write `.html` files on this computer, and only replaces earlier exports, when told to. Without a path, the file goes to Downloads. The app shows a message each time | The export was already asked for in the chat, so a second question gets in the way. Text hidden in a diagram could steer Claude, so the app limits what it can write | In `electron/place.ts` |
| **Read-only is not protection.** The diagram is readable inside the file | Anyone who can view it can also copy it | Hiding parts would have to happen before exporting |

A small diagram takes about 230 KB, mostly fonts. The 102,051-box speed test takes 13 MB.

## Version 0.4, Infinigram on GitHub, 22 December 2026

The app got its new name, moved to GitHub, and got Windows and Mac builds made by GitHub Actions.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Infinigram starts fresh.** Settings, recent files and unsaved work kept under the old name are not carried over | Few people used the old name, and it keeps the code simple | None needed |
| **Diagram files still end in `.izd`** | Files saved with earlier versions keep opening | Easy now, harder once others have files |
| **Every push to `main` publishes a release** (since 25 December a dev version), once its tests pass. The last version number goes up by itself. Pushes to other branches only run the tests | The newest code is always ready to download. Mac minutes cost about ten times Linux ones on a private repository, so branches skip them | In `.github/workflows/build.yml` and `build/next-version.ts` |
| **A build that GitHub had no machine for starts again by itself**, up to 11 times. Every second try uses an Intel Mac | GitHub gives up after 15 minutes when Macs are scarce. Builds that fail their tests, or that someone cancels, are not retried | In `.github/workflows/retry.yml` |
| **One Mac download for Apple and Intel chips** | Nobody has to know which chip they have. It is about twice the size | One line in `package.json` |
| **Not signed with paid certificates.** The Mac app has a free "ad-hoc" signature | Without any signature, a Mac with an Apple chip refuses to run it. People still get a warning the first time | Certificates from Apple and a Windows certificate seller, then a small change |
| **A packaged app is published only if it passes the tests** on its own system | The app had never run on a Mac before this | None needed |
| **Windows and Mac do not wait for each other** (changed 24 December). The first one done creates the release, and the other adds its file | Macs can be scarce on GitHub. The cost is that a release can have a file for one system only, for a while, or for good if the other build fails. The app skips a version that has no file for its system | In `build/publish.sh` |

## Version 0.3, Claude can read and suggest, 22 December 2026

Adds MCP, for Claude Code and Claude Desktop.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Claude suggests, you accept.** A suggestion is one set: accept or reject all of it. One undo takes it back | You stay in charge of the diagram, and text hidden in a diagram from someone else cannot trick Claude into changing yours | An "accept without asking" switch would be small, but removes that protection |
| **Suggestions appear on the diagram straight away**, unless you are dragging, typing or have a window open. You can look around but not edit until you accept, reject or press Hide | You see exactly what you would get | Easy |
| **Claude never gives positions for boxes** (since then, it can for lines). It says what goes where, and the app finds a spot. Only a full box gets rearranged | Models are poor at coordinates | In `propose.ts` |
| **It works on the diagram that is open in the app**, not on files | No clashes between two copies, and you can watch | A larger job |
| **On by default, with a switch** in Menu, then Connect Claude | Nothing is sent anywhere until you add the app to Claude yourself. After that, what Claude reads goes to Anthropic | One line |
| **A private line on this computer, not a network port** | Web pages and other computers cannot reach it. The password file is readable by your account only | None needed |
| **The app itself still never goes online** (since then it does look for updates) | Only Claude does | None needed |
| **An extension file for Claude Desktop, one command for Claude Code** | Claude Desktop includes what the extension needs. Claude Code needs Node.js | None needed |

**Not built:** opening or saving files from Claude, drawing by hand or adding pictures from Claude, accepting part of a suggestion, and an assistant inside the app.

## Version 0.2, 22 December 2026

Turns the prototype into an app that can be installed and used for real systems.

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Same look, zoom and file format, new code underneath** | The prototype's design worked. Its code was too tangled to build on, so it is now TypeScript in separate parts, with tests. Prototype files still open | None needed |
| **Windows installer first** | The first users are on Windows | Linux and Mac use the same code. The Mac package must be made on a Mac |
| **The installer is not signed** | Signing needs a paid certificate. Windows warns on first run | Buy a certificate, then a small change |
| **Nothing goes online** (since then, only the check for updates does) | Architecture diagrams are sensitive. Spell-check is off, and its language list is empty, because Electron would otherwise download a dictionary from Google. The desktop test checks this | One line |
| **The app never overwrites your file until you save.** Unsaved work is kept separately | A crash loses nothing, and a stray edit cannot damage a saved file | Easy to add automatic saving |
| **Files end in `.izd`** | So double-clicking opens the app. Inside it is still plain JSON, good for Git | Easy |
| **Tidy only works on the level you are looking at** | Rearranging levels you cannot see would be a nasty surprise. It is one undo step | Easy |
| **Tidy folds long chains into rows that run back and forth** | One long line would be too small to read. The cost is that some arrows point left | In `layout.ts` |
| **Database import reads SQL text, not a live database** | No passwords or connections to manage. Every database can export its schema as SQL | A larger job |
| **Imported foreign keys join column to column** | Zoomed out the arrow joins the tables. Zoomed in it lands on the exact column | In `edit.ts` |
| **Tables and classes open sooner than other boxes** | Their columns are the point of an ERD | Two numbers in `geometry.ts` |
| **Arrows go around boxes** when a clear way exists | Before, they passed behind | In `routes.ts` |
| **Arrows that share a way run side by side**, like lines on a transit map | They used to lie on top of each other. The space between them grows as you zoom in, up to room for a label on each. Lines are put in the order that crosses least. Where boxes leave little room they sit closer | In `lanes.ts`. The spacing is `LANE` in `paint.ts` |
| **A label never covers another label or a line beside its own** | It moves along its arrow to a clear place, and reads from bottom to top between upright lines. If there is no clear place it waits until you zoom in, or select the arrow | In `paint.ts` |
| **Still no AI or MCP code** (now built, see 0.3) | Left for a later version. Tidy and the edit commands are the parts it was waiting for | Design is in `ARCHITECTURE.md` |

**Not built:** automatic updates (now built), importing code into classes, PDF export, editing with other people, a hand-drawn style.

**Tests stay out of the way:** they never open a window, take focus or show a message box. The desktop test starts the app with `--hidden`, which draws off screen.

**Tested where:** built and tested on Linux. On Windows it installs its packages, builds and starts from source. The Windows installer has not been run, and nothing has been tried on a Mac.

## Version 0.1, the prototype

21 December 2026. Where these differ from the list above, the list above is current.

### Worth a look

| Decision | Why | What it would take to change |
| --- | --- | --- |
| **Scroll zooms.** Drag pans | Zooming is the point of the app. Excalidraw's scroll pans instead | Already a switch in Menu |
| **Clean lines, not a hand-drawn look** | Small text and dense tables stay readable at every depth. What Excalidraw does well here is flexibility and icons, not the sketchy style | An added "sketchy" switch, in the drawing code only |
| **Everything is a box that can hold more boxes** | One rule covers services, classes, tables and columns, and gives endless depth | This is the foundation, so it is costly to change later |
| **Types suggest, they never restrict.** A box drawn in a service starts as a component, in a component as a class, and so on | Quick for the common case, and you can still put anything anywhere | Easy |
| **Electron for the desktop** | It ships the same browser engine on all three systems. Reasons and alternatives are in `ARCHITECTURE.md` | Small now: the shell is two short files |
| **No AI or MCP code yet** | Left for a later version. The model already has the edit commands it would need | Design is in `ARCHITECTURE.md` |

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
- **Arrows route themselves**, with one or two bends. They do not steer around other boxes yet.
- **Colours are a fixed set of seven**, because each needs a light and a dark version.

### Shapes and icons

- **The preloaded shapes are vendor-neutral**: people and apps, compute, data, messaging, network, security, and code.
- **Icons are from Lucide**: about 2,200, free to use, one consistent style.
- **You can add SVGs, pictures and Excalidraw libraries.** Excalidraw items arrive as single pictures with clean lines, not as editable parts. Pictures embedded in an Excalidraw library are skipped.
- **Your own icons are saved inside the diagram file**, so a shared file is complete. A new diagram starts with the icons from the one you had open.

### Files

- **Diagrams are plain JSON.** Easy to read, compare in Git, and give to a model.
- **The app keeps a copy of your last diagram on this device** between sessions. Diagrams over 20,000 boxes are not copied, so save those yourself.
- **Picture export is PNG of the current view.** SVG and PDF are not built.

### Not built

Sharing or editing with others, printing, importing existing code or database schemas, installers, and automatic updates. Installers need code signing certificates for Mac and Windows.
