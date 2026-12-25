// Records what the TypeScript app does, for the Rust tests: node rust/reference/record.mjs [folder] [topic ...]
import { spawn } from 'node:child_process';
import { readdirSync, rmSync, statSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build as esbuild } from 'esbuild';
import { build as vite } from 'vite';

const here = path.dirname(fileURLToPath(import.meta.url)),
  root = path.resolve(here, '../..'),
  tmp = path.join(here, '.build');
process.chdir(root);
const [to, ...only] = process.argv.slice(2);
const out = path.resolve(to ?? path.join(here, 'data'));
const TOPICS = [
  'routes',
  'steer',
  'lanes',
  'layout',
  'tidy',
  'sql',
  'ask',
  'propose',
  'ops',
  'convert',
  'camera',
  'scene',
];
const topics = only.length ? only : TOPICS;

rmSync(tmp, { recursive: true, force: true });
if (!only.length) rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

/** Puts the stand-ins between the code under test and what it imports. */
const spies = {
  name: 'spies',
  setup(b) {
    b.onResolve({ filter: /^@dagrejs\/dagre$/ }, (a) =>
      a.importer.endsWith(path.join('src', 'layout.ts')) ? { path: path.join(here, 'lib/dagre-spy.js') } : undefined,
    );
    b.onResolve({ filter: /^vitest$/ }, () => ({ path: path.join(here, 'lib/vitest-stub.js') }));
    b.onResolve({ filter: /^\.\.\/src\/sql$/ }, (a) =>
      a.importer.endsWith('sql.test.ts') ? { path: path.join(here, 'lib/sql-spy.ts') } : undefined,
    );
  },
};
const node = (topic) =>
  esbuild({
    entryPoints: [path.join(here, topic === 'scene' ? 'scene/record.ts' : `topics/${topic}.ts`)],
    outfile: path.join(tmp, topic + '.mjs'),
    bundle: true,
    platform: 'node',
    format: 'esm',
    target: 'node22',
    external: topic === 'scene' ? ['playwright', 'vite'] : [],
    plugins: [spies],
    logLevel: 'warning',
  });
const run = (topic, args = []) =>
  new Promise((ok, no) => {
    const start = Date.now();
    const p = spawn(process.execPath, [path.join(tmp, topic + '.mjs'), out, ...args], { stdio: 'inherit' });
    p.on('exit', (code) => {
      console.log(`(${topic} ${((Date.now() - start) / 1000).toFixed(1)} s)`);
      code ? no(new Error(topic + ' failed')) : ok();
    });
  });

const pageDir = path.join(tmp, 'page'),
  appDir = path.join(tmp, 'app');
await Promise.all(topics.map(node));
if (topics.includes('scene')) {
  await vite({
    configFile: false,
    root: path.join(here, 'scene/page'),
    base: './',
    publicDir: path.join(root, 'public'),
    logLevel: 'error',
    build: { outDir: pageDir, emptyOutDir: true, target: 'es2023', minify: false, chunkSizeWarningLimit: 5000 },
  });
  // The app itself, built from the sources as they are now.
  await vite({ root, logLevel: 'error', build: { outDir: appDir, emptyOutDir: true } });
}
await Promise.all(topics.map((t) => run(t, t === 'scene' ? [pageDir, appDir] : [])));
rmSync(tmp, { recursive: true, force: true });

let total = 0;
const size = (dir) => {
  for (const f of readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, f.name);
    if (f.isDirectory()) size(p);
    else total += statSync(p).size;
  }
};
size(out);
console.log(`${(total / 1e6).toFixed(1)} MB in ${path.relative(root, out) || out}`);
