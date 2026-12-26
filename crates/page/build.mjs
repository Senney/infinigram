// Builds the parts of the exported page into dist/ (or the folder given): node crates/page/build.mjs
// esbuild (a dev dependency of this repository) makes the script and style smaller, and wasm-opt from the `binaryen`
// package, or WASM_OPT, the WebAssembly. Both are optional.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { shortNotice } from '../../installer/licences.mjs';

const here = path.dirname(fileURLToPath(import.meta.url)),
  root = path.resolve(here, '../..'),
  out = path.resolve(process.argv[2] ?? path.join(here, 'dist'));
const read = (f) => readFileSync(f, 'utf8').replace(/\r\n/g, '\n');
const require = createRequire(path.join(root, 'package.json'));
const optional = (name) => {
  try {
    return require(name);
  } catch {
    return null;
  }
};
mkdirSync(out, { recursive: true });

// A profile of its own, so that nothing else in the shared target folder is rebuilt.
const level = process.env.PAGE_OPT_LEVEL ?? 's';
// PAGE_LTO=off builds quicker, for tests that only need a page to be there.
const profile = Object.entries({
  inherits: '"release"',
  'opt-level': /^\d$/.test(level) ? level : `"${level}"`,
  lto: `"${process.env.PAGE_LTO ?? 'fat'}"`,
  panic: '"abort"',
  strip: 'true',
}).flatMap(([k, v]) => ['--config', `profile.page.${k}=${v}`]);
const messages = execFileSync(
  'cargo',
  ['rustc', '-p', 'infinigram-page', '--lib', '--crate-type', 'cdylib', '--target', 'wasm32-unknown-unknown']
    .concat(['--profile', 'page', '--message-format=json-render-diagnostics'], profile),
  { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28 },
);
const built = messages
  .split('\n')
  .filter(Boolean)
  .map((l) => JSON.parse(l))
  .flatMap((m) => m.filenames ?? [])
  .find((f) => f.endsWith('infinigram_page.wasm'));
const wasm = path.join(out, 'viewer.wasm');
copyFileSync(built, wasm);

/** How to run wasm-opt: the command and what goes before its arguments. Null when there is none. */
function wasmOpt() {
  if (process.env.WASM_OPT) return [process.env.WASM_OPT, []];
  try {
    const script = path.join(path.dirname(require.resolve('binaryen')), 'bin', 'wasm-opt');
    return existsSync(script) ? [process.execPath, [script]] : null;
  } catch {
    return null;
  }
}
const opt = wasmOpt();
if (opt) {
  const [command, first] = opt;
  const args = ['-Os', '--enable-bulk-memory', '--enable-sign-ext', '--enable-mutable-globals'];
  args.push('--enable-nontrapping-float-to-int', '--enable-multivalue', '--enable-reference-types');
  execFileSync(command, [...first, ...args, '--strip-debug', '--strip-producers', wasm, '-o', wasm]);
}
const packed = gzipSync(readFileSync(wasm), { level: 9 });
writeFileSync(`${wasm}.gz`, packed);

const esbuild = optional('esbuild');
const minify = (code, loader) =>
  esbuild ? esbuild.transformSync(code, { minify: true, loader, target: 'es2023', charset: 'utf8' }).code : code;
const script = minify(read(path.join(here, 'web/main.js')), 'js').trim(),
  style = minify(read(path.join(here, 'web/style.css')), 'css').trim();
if (/<\/script|<!--/i.test(script) || /<\/style/i.test(style)) throw new Error('The page would end its own element.');

const FONTS = [
  ['Schibsted Grotesk', 400, 'schibsted-grotesk-latin-400-normal'],
  ['Schibsted Grotesk', 500, 'schibsted-grotesk-latin-500-normal'],
  ['Schibsted Grotesk', 700, 'schibsted-grotesk-latin-700-normal'],
  ['JetBrains Mono', 400, 'jetbrains-mono-latin-400-normal'],
  ['JetBrains Mono', 600, 'jetbrains-mono-latin-600-normal'],
];
const fonts = FONTS.map(([family, weight, file]) => {
  const data = readFileSync(path.join(root, `assets/fonts/${file}.woff2`)).toString('base64');
  return `@font-face{font-family:"${family}";font-weight:${weight};src:url(data:font/woff2;base64,${data})}`;
}).join('');

/** Notices for what every exported file contains: the icons in full, the fonts by link, as their license allows. */
function notices(all) {
  const end = all.indexOf('JetBrains Mono (font)');
  if (end < 0 || !all.startsWith('ISC License')) throw new Error('LICENSES.txt no longer starts with the icons.');
  const text = `Icons: Lucide

${all.slice(0, end).trim()}

Fonts, under the SIL Open Font License 1.1, https://openfontlicense.org
JetBrains Mono: Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)
Schibsted Grotesk: Copyright 2023 The Schibsted-Grotesk Project Authors (https://github.com/schibsted/schibsted-grotesk)

${shortNotice('infinigram-page', 'wasm32-unknown-unknown')}`;
  if (/--!?>/.test(text)) throw new Error('The notices would end the comment they are in.');
  return text;
}

const parts = {
  'viewer.js': script,
  'style.css': style,
  'fonts.css': fonts,
  'body.html': read(path.join(here, 'web/body.html')).trim(),
  'licenses.txt': notices(read(path.join(root, 'LICENSES.txt'))),
};
for (const [name, data] of Object.entries(parts)) writeFileSync(path.join(out, name), data);
const size = (f) => statSync(path.join(out, f)).size;
console.log(
  `${out}: wasm ${size('viewer.wasm')} (${packed.length} packed, ${opt ? 'wasm-opt' : 'no wasm-opt'}), ` +
    Object.keys(parts)
      .map((f) => `${f} ${size(f)}`)
      .join(', '),
);
