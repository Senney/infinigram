// Small changes made while building, so that the tests in test/ can be run and watched. Nothing in the files changes.
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

function change(code, file, edits) {
  for (const [from, to] of edits) {
    if (!code.includes(from)) throw new Error(`The recorder cannot find this in ${file} any more: ${from}`);
    code = code.replace(from, () => to);
  }
  return code;
}

// ---------- the app ----------
const APP = {
  // Ids are counted, not random.
  'src/util.ts': (c) =>
    change(c, 'src/util.ts', [
      ['export const uid = () =>', 'let made = 0;\nexport const uid = () => `made${++made}`;\nconst random = () =>'],
    ]),
  // __overlay() draws what lies over the diagram (selection, handles, the gesture) into an SVG.
  'src/stage.ts': (c) =>
    "import { SvgSurface } from './svg';\n" +
    change(c, 'src/stage.ts', [
      ['export const g =', 'export let g ='],
      ['export const context =', 'export let context ='],
    ]) +
    `
(window as any).__overlay = () => {
  const s: any = new SvgSurface(Math.round(view.W), Math.round(view.H), context),
    real = g,
    ctx = context;
  s.strokeRect = (x: number, y: number, w: number, h: number) => {
    s.beginPath();
    s.moveTo(x, y);
    s.lineTo(x + w, y);
    s.lineTo(x + w, y + h);
    s.lineTo(x, y + h);
    s.closePath();
    s.stroke();
  };
  g = context = s;
  try {
    stage.marks();
  } finally {
    g = real;
    context = ctx;
  }
  return s.toString();
};
`,
  'src/main.ts': (c) =>
    c +
    `
(window as any).__state = () => ({
  camera: { box: view.cam.f.id, x: view.cam.x, y: view.cam.y, k: view.cam.k },
  W: view.W,
  H: view.H,
  inset: view.inset,
  theme: document.documentElement.dataset.theme || 'light',
  selected: store.S.map((n) => n.id),
  edge: store.edge?.id ?? null,
  marks: store.marks ? [...store.marks] : null,
  diagram: JSON.stringify(store.D),
});
`,
  'src/paint.ts': (c) =>
    change(c, 'src/paint.ts', [
      [
        'export function toSvg(style: string): string {',
        'export function toSvg(style: string): string {\n  (window as any).__last = (window as any).__state();',
      ],
    ]),
  // __ops collects the changes made, with a removed property written as null.
  'src/store.ts': (c) =>
    change(c, 'src/store.ts', [
      [
        'const back = store.D.apply(ops);',
        `(window as any).__ops?.push(
    JSON.parse(
      JSON.stringify(
        ops.map((o: any) =>
          o.v && ['set', 'eset', 'mv'].includes(o.t)
            ? { ...o, v: Object.fromEntries(Object.entries(o.v).map(([k, v]) => [k, v === undefined ? null : v])) }
            : o,
        ),
      ),
    ),
  );
  const back = store.D.apply(ops);`,
      ],
    ]),
};
export function instrument(root) {
  const done = new Set();
  return {
    name: 'instrument',
    enforce: 'pre',
    transform(code, id) {
      const file = path.relative(root, id).replaceAll(path.sep, '/');
      if (!APP[file]) return;
      done.add(file);
      return APP[file](code);
    },
    buildEnd() {
      const missed = Object.keys(APP).filter((f) => !done.has(f));
      if (missed.length) throw new Error('The recorder did not see ' + missed.join(', '));
    },
  };
}

// ---------- the tests ----------
const EDITS = {
  'harness.mjs': [
    ['process.argv[2]', 'undefined'],
    ['preview({ preview:', 'preview({ configFile: false, build: { outDir: globalThis.__app }, preview:'],
    ['p.setDefaultTimeout(6000);', 'p.setDefaultTimeout(6000);\n  globalThis.__watch(p);'],
    ["await f();\n      console.log('ok   ' + name);", 'await globalThis.__case(p, name, f);'],
    ['process.exit(bad ? 1 : 0);', 'if (bad) process.exit(1);'],
  ],
  'gestures.mjs': [
    [
      "const file = new URL('./looks/",
      "globalThis.__gestures = { GESTURES, diagram: scene() };\nconst file = new URL('./looks/",
    ],
  ],
};
/** For esbuild. The tests keep finding their files in test/, and what they compare with goes by the recorder. */
export function watched(root) {
  const test = path.join(root, 'test');
  return {
    name: 'watched',
    setup(b) {
      b.onResolve({ filter: /^\.\/saved\.mjs$/ }, (a) =>
        a.resolveDir === test ? { path: path.join(root, 'rust/reference/tests/saved.ts') } : undefined,
      );
      b.onLoad({ filter: /\.mjs$/ }, (a) => {
        if (path.dirname(a.path) !== test) return;
        const file = path.basename(a.path),
          code = change(readFileSync(a.path, 'utf8'), 'test/' + file, EDITS[file] ?? []);
        return {
          contents: code.replaceAll('import.meta.url', JSON.stringify(pathToFileURL(a.path).href)),
          loader: 'js',
        };
      });
    },
  };
}
