# Infinite Zoom Diagrams (prototype)

System diagrams you can zoom into without end: architecture, service, component, class, method, code. Or a database, its tables, a column, and the states inside that column.

## Run the desktop app

You need [Node.js](https://nodejs.org).

```
npm install
npm start
```

The desktop app has been run and tested on Linux only. The same code should run on Windows and Mac, but nobody has tried it there yet.

To use it in a browser instead, run `npm run web` and open http://127.0.0.1:8123.

## What is in here

| File | What it does |
| --- | --- |
| `model.js` | The diagram and every change to it. No drawing or browser code |
| `app.js` | Camera, drawing, tools, panels and files |
| `library.js` | The built-in shapes and colours |
| `convert.js` | Imports SVGs, pictures and Excalidraw libraries |
| `icons.js` | Lucide icons (ISC licence, see `LICENSES.txt`) |
| `sample.js` | The example shop |
| `desktop/` | The Electron shell: window, menus, open and save |
| `test/` | Tests for the model, the editor and the desktop app |

`DECISIONS.md` lists the choices made and why. `ARCHITECTURE.md` covers speed, AI models and MCP.

## Tests

`npm test` checks the model. The other two need Playwright: `node test/ui.js` (with the web server running) and `node test/desktop.js`.
