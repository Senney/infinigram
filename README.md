# Infinite Zoom Diagrams

System diagrams you can zoom into without end: architecture, service, component, class, method, code. Or a database, its tables, a column, and the values that column can hold.

## Use it

**Windows:** run `Infinite-Zoom-Diagrams-Setup-0.2.1.exe`. It is not signed, so Windows will warn you the first time: choose "More info", then "Run anyway".

**From source, on any system:** install [Node.js](https://nodejs.org) 22 or later, then:

```
npm install
npm start
```

`npm run dev` runs it in a browser instead, and reloads as you change the code.

## Where things are

| Folder or file | What it does |
| --- | --- |
| `src/model.ts` | The diagram and every change to it. No drawing or browser code |
| `src/camera.ts`, `src/geometry.ts` | Zoom, flying, and where things are on screen |
| `src/paint.ts`, `src/svg.ts` | Drawing, to the screen and to SVG |
| `src/routes.ts`, `src/layout.ts` | Arrow paths and automatic layout |
| `src/sql.ts` | Reads a database schema |
| `src/edit.ts` | Every editing command |
| `src/panels.ts`, `src/pointer.ts`, `src/keys.ts`, `src/files.ts` | Panels, mouse, keyboard, files |
| `electron/` | The desktop shell: window, menus, disk, crash recovery |
| `test/` | Tests |

`DECISIONS.md` lists the choices made and why. `ARCHITECTURE.md` covers speed, AI models and MCP.

## Check and package

| Command | What it does |
| --- | --- |
| `npm run typecheck`, `npm test` | Types, and tests for the model, layout, arrows and SQL reader |
| `npm run build`, then `npm run test:ui` | Drives the editor in a real browser. Run `npx playwright install chromium` once first |
| `npm run test:desktop` | Drives the real desktop app off screen, so no window opens and nothing takes focus |
| `npm run dist:win` | Windows installer. Needs [NSIS](https://nsis.sourceforge.io) |
| `npm run dist:mac`, `npm run dist:linux` | Mac and Linux packages. The Mac one has to be made on a Mac |
