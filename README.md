# Infinigram

System diagrams you can zoom into without end: architecture, service, component, class, method, code. Or a database, its tables, a column, and the values that column can hold.

## Use it

Download the [newest stable version](https://github.com/Senney/infinigram/releases/latest). It is not signed with a paid certificate, so your computer will warn you the first time.

**Windows:** run `Infinigram-Setup-….exe`. At the warning, choose "More info", then "Run anyway".

**Mac:** open `Infinigram-….dmg` and drag Infinigram to Applications. Open it once and dismiss the warning, then go to System Settings, Privacy & Security, and choose "Open Anyway".

**Updates:** the app looks for a newer version when it opens and every four hours, downloads it in the background, and installs it the next time you close the app. A small notice at the top says when one is ready. **Menu** has "Check for updates", and a switch to turn automatic updates off. Versions up to 0.4.1 cannot do this, so install a newer one by hand once.

**Dev versions:** every change is also released straight away, as a version such as `0.4.5-dev.1798192800000`. They are marked "Pre-release" on the [Releases page](https://github.com/Senney/infinigram/releases). A dev version updates itself to the newest dev version, and a stable version only to newer stable ones. To switch from one to the other, download the other kind and install it over the one you have.

**From source, on any system:** install [Node.js](https://nodejs.org) 22 or later, then:

```
npm install
npm start
```

`npm run dev` runs it in a browser instead, and reloads as you change the code.

## Follow the lines

Click a box to see its lines: blue ones run into it, orange ones run out of it. Lines that join something deeper inside the box count too. The button that counts them, in the panel on the right, opens a list below the outline. Click a name there to fly to that box and see its links in turn.

## Steer a line

Lines find their own way around boxes. To choose the way yourself, click a line, then pull it where you want it. Each pull leaves a dot that the line has to pass. Drag a dot to move it, or double-click it to remove it. **Automatic path** in the panel on the right forgets all the dots.

## Share a diagram

Choose **Menu**, then **Export as interactive HTML**. You get one file that opens in any modern browser, without Infinigram and without internet. People can zoom, find things, follow the outline and read the details, but not change anything. The file holds the whole diagram, at every level, not only what is on your screen.

## Connect Claude

With the app open, choose **Menu**, then **Connect Claude…**

- **Claude Desktop:** press "Add to Claude Desktop", then Install in the window that opens. Or drag `infinigram.mcpb` into Claude Desktop.
- **Claude Code:** copy the command shown and run it once in a terminal. It needs Node.js 20 or later.

Then ask things like "what talks to the orders database in my open diagram?" or "add a cache next to Checkout", or "make the refunds line go below Billing". The app has to be open. Changes show up in the app as a suggestion, and nothing changes until you press Accept. You can also ask Claude to "export my diagram as HTML", to your Downloads folder or a place you name. Other AI apps that support MCP can run the same server: `node server.cjs`, with the path that the Claude Code command shows.

## Where things are

| Folder or file | What it does |
| --- | --- |
| `src/model.ts` | The diagram and every change to it. No drawing or browser code |
| `src/kinds.ts`, `src/shapes.ts` | What each type of box and each shape is. `src/library.ts` offers them in the panel |
| `src/camera.ts`, `src/geometry.ts` | What the window looks at: zoom, flying, and what is under the pointer |
| `src/where.ts`, `src/arrows.ts` | Where boxes, arrows and labels go, for any diagram seen from anywhere. No drawing or browser code |
| `src/paint.ts`, `src/svg.ts` | Drawing what those worked out, to the screen, to a picture and to SVG |
| `src/routes.ts`, `src/lanes.ts`, `src/layout.ts` | Arrow paths, keeping arrows apart, and automatic layout |
| `src/steer.ts`, `src/bend.ts` | Lines that were given points to pass: working out the path, and the dots to drag |
| `src/links.ts` | Which lines run into and out of a box |
| `src/sql.ts` | Reads a database schema |
| `src/edit.ts` | Every editing command |
| `src/gestures.ts`, `src/preview.ts`, `src/pointer.ts` | What can be done by dragging on the canvas, showing a change before it is made, and which one a press starts |
| `src/panels.ts`, `src/keys.ts`, `src/files.ts` | Panels, keyboard, files |
| `src/browse.ts`, `src/stage.ts` | Outline, breadcrumbs, find and the canvas in its window. Shared by the editor and exported pages |
| `src/page.ts`, `src/viewer/`, `build/viewer.ts` | The interactive HTML export: puts the file together, the page inside it, and the step that bundles that page |
| `src/ask.ts`, `src/propose.ts`, `src/review.ts`, `src/link.ts` | What AI apps can read, how a suggestion gets its layout, the Accept and Reject bar, and the answers |
| `mcp/` | The MCP server that Claude starts |
| `electron/` | The desktop shell: window, menus, disk, crash recovery, updates, and the private line to the MCP server |
| `test/` | Tests |

`DECISIONS.md` lists the choices made and why. `ARCHITECTURE.md` covers speed, AI models and MCP.

## Check and package

| Command | What it does |
| --- | --- |
| `npm run typecheck`, `npm test` | Types, and tests for the model, layout, arrows and SQL reader |
| `npm run build`, then `npm run test:ui` | Drives the editor in a real browser, and compares what is drawn, what each type of box does, and every gesture on the canvas, with what was saved in `test/looks/` and `test/pictures/`. Run `npx playwright install chromium` once first |
| `UPDATE=1 npm run test:ui` | After a change that is meant to show: saves the new look and behaviour in `test/looks/` and `test/pictures/`. Look through what changed there before committing it |
| `npm run test:desktop` | Drives the real desktop app off screen, so no window opens and nothing takes focus |
| `npm run test:mcp` | Talks to the real app through the real MCP server, also off screen |
| `npm run test:update` | Checks for updates against a pretend release page. On GitHub's Windows and Mac machines it also updates an installed app |
| `npm run dist:win` | Windows installer. Needs [NSIS](https://nsis.sourceforge.io) |
| `npm run dist:mac`, `npm run dist:linux` | Mac and Linux packages. The Mac one has to be made on a Mac |

To cover something new in the pictures, put a made-up diagram in `test/corpus/` and save its pictures. When a picture differs, `test-results/` has the old one, the new one and the difference side by side. On GitHub they are attached to the failed build as `picture-differences`.

## Pull requests

A pull request that changes how something looks must include one or more screenshots in its description that show the change working. Put the pictures in `docs/screenshots/` and link them from the description.

## Publish a new version

**Dev:** merge a pull request, or push to `main`. GitHub Actions tests the app, builds it for Windows and Mac, runs the same tests on the built apps, and puts them on the Releases page as a pre-release. The version is the next patch after the newest stable one, then `-dev.` and the time of the push in milliseconds.

**Stable:** open [the Build workflow](https://github.com/Senney/infinigram/actions/workflows/build.yml) and choose "Run workflow". Keep the branch on `main`, and choose the step from the newest stable version: patch (0.4.4 to 0.4.5), minor (0.4.4 to 0.5.0) or major (0.4.4 to 1.0.0). This builds and tests what is on `main` at that moment, and publishes it as the latest release. The version in `package.json` plays no part.

The system that is done first creates the release, and the other adds its file, so a release can have one file for a while. Pushes to other branches only run the tests. `.github/workflows/build.yml` has the details.
