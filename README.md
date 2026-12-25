# Infinigram

System diagrams you can zoom into without end: architecture, service, component, class, method, code. Or a database, its tables, a column, and the values that column can hold.

## Use it

Download the newest version from the [Releases page](https://github.com/Senney/infinigram/releases). It is not signed with a paid certificate, so your computer will warn you the first time.

**Windows:** run `Infinigram-Setup-….exe`. At the warning, choose "More info", then "Run anyway".

**Mac:** open `Infinigram-….dmg` and drag Infinigram to Applications. Open it once and dismiss the warning, then go to System Settings, Privacy & Security, and choose "Open Anyway".

**Updates:** the app looks for a newer version when it opens and every four hours, downloads it in the background, and installs it the next time you close the app. A small notice at the top says when one is ready. **Menu** has "Check for updates", and a switch to turn automatic updates off. Versions up to 0.4.1 cannot do this, so install a newer one by hand once.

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
| `src/camera.ts`, `src/geometry.ts` | Zoom, flying, and where things are on screen |
| `src/paint.ts`, `src/svg.ts` | Drawing, to the screen and to SVG |
| `src/routes.ts`, `src/lanes.ts`, `src/layout.ts` | Arrow paths, keeping arrows apart, and automatic layout |
| `src/steer.ts`, `src/bend.ts` | Lines that were given points to pass: working out the path, and the dots to drag |
| `src/links.ts` | Which lines run into and out of a box |
| `src/sql.ts` | Reads a database schema |
| `src/edit.ts` | Every editing command |
| `src/panels.ts`, `src/pointer.ts`, `src/keys.ts`, `src/files.ts` | Panels, mouse, keyboard, files |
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
| `npm run build`, then `npm run test:ui` | Drives the editor in a real browser. Run `npx playwright install chromium` once first |
| `npm run test:desktop` | Drives the real desktop app off screen, so no window opens and nothing takes focus |
| `npm run test:mcp` | Talks to the real app through the real MCP server, also off screen |
| `npm run test:update` | Checks for updates against a pretend release page. On GitHub's Windows and Mac machines it also updates an installed app |
| `npm run dist:win` | Windows installer. Needs [NSIS](https://nsis.sourceforge.io) |
| `npm run dist:mac`, `npm run dist:linux` | Mac and Linux packages. The Mac one has to be made on a Mac |

## Pull requests

A pull request that changes how something looks must include one or more screenshots in its description that show the change working. Put the pictures in `docs/screenshots/` and link them from the description.

## Publish a new version

Push to `main`. GitHub Actions tests the app, builds it for Windows and Mac, runs the same tests on the built apps, and puts them on the Releases page. The system that is done first creates the release, and the other adds its file, so a release can have one file for a while. The last number of the version goes up by one each time, so 0.4.1 follows 0.4.0.

For a bigger step, such as 0.5.0, run `npm version minor --no-git-tag-version` and include that change in the push. Pushes to other branches only run the tests. `.github/workflows/build.yml` has the details.
