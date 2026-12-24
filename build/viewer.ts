// Bundles src/viewer into text that the app writes into exported HTML files: import viewer from 'virtual:viewer'.
import { build } from 'esbuild';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import type { Plugin } from 'vite';
import type { Viewer } from '../src/page';

const ID = 'virtual:viewer',
  BODY = 'src/viewer/body.html',
  LICENSES = 'LICENSES.txt';

/** Notices for what every exported file contains: the icons in full, the fonts by link, as their license allows. */
function notices(all: string) {
  const end = all.indexOf('JetBrains Mono (font)');
  if (end < 0 || !all.startsWith('ISC License')) throw new Error(`${LICENSES} no longer starts with the icons.`);
  const text = `Icons: Lucide

${all.slice(0, end).trim()}

Fonts, under the SIL Open Font License 1.1, https://openfontlicense.org
JetBrains Mono: Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)
Schibsted Grotesk: Copyright 2023 The Schibsted-Grotesk Project Authors (https://github.com/schibsted/schibsted-grotesk)`;
  if (/--!?>/.test(text)) throw new Error('The notices would end the comment they are in.');
  return text;
}

async function bundle(): Promise<{ viewer: Viewer; inputs: string[] }> {
  const { outputFiles, metafile } = await build({
    entryPoints: ['src/viewer/main.ts'],
    outdir: 'viewer', // only names the results, nothing is written
    write: false,
    bundle: true,
    minify: true,
    metafile: true,
    format: 'iife',
    target: 'es2023',
    plugins: [
      {
        name: 'no-icons', // all 2,000 are half a megabyte, so each file brings only those it uses
        setup: (b) => b.onLoad({ filter: /[\\/]icons\.json$/ }, () => ({ contents: '{}', loader: 'json' })),
      },
    ],
  });
  const text = (ext: string) => outputFiles.find((f) => f.path.endsWith(ext))!.text.trim();
  const script = text('.js'),
    style = text('.css');
  if (/<\/script|<!--/i.test(script) || /<\/style/i.test(style))
    throw new Error('The viewer would end its own element.');
  return {
    viewer: {
      script,
      hash: createHash('sha256').update(script).digest('base64'),
      style,
      body: (await readFile(BODY, 'utf8')).replace(/\r\n/g, '\n').trim(),
      licenses: notices((await readFile(LICENSES, 'utf8')).replace(/\r\n/g, '\n')),
    },
    inputs: [...Object.keys(metafile.inputs), BODY, LICENSES],
  };
}

export const viewer = (): Plugin => ({
  name: 'viewer',
  resolveId: (id) => (id === ID ? '\0' + ID : undefined),
  async load(id) {
    if (id !== '\0' + ID) return;
    const { viewer, inputs } = await bundle();
    for (const f of inputs) this.addWatchFile(path.resolve(f));
    return `export default ${JSON.stringify(viewer)}`;
  },
});
