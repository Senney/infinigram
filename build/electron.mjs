// Compiles the desktop shell. The preload script must be CommonJS because it runs sandboxed.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { build } from 'esbuild';
await build({
  entryPoints: ['electron/main.ts', 'electron/preload.ts'],
  outdir: 'dist-electron',
  outExtension: { '.js': '.cjs' },
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  external: ['electron'],
});

// The MCP server: one file with everything in it, so that Node can run it from anywhere.
const { version } = JSON.parse(readFileSync('package.json', 'utf8'));
await build({
  entryPoints: ['mcp/server.ts'],
  outfile: 'dist-electron/server.cjs',
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node20',
  define: { VERSION: JSON.stringify(version) },
  legalComments: 'inline',
});
// The same server as an extension for Claude Desktop.
const dir = path.join('dist-electron', 'extension');
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
copyFileSync('dist-electron/server.cjs', path.join(dir, 'server.cjs'));
copyFileSync('build/icon.png', path.join(dir, 'icon.png'));
copyFileSync('LICENSES.txt', path.join(dir, 'LICENSES.txt'));
const manifest = JSON.parse(readFileSync('mcp/manifest.json', 'utf8'));
writeFileSync(path.join(dir, 'manifest.json'), JSON.stringify({ ...manifest, version }, null, 2));
const cli = path.join('node_modules', '@anthropic-ai', 'mcpb', 'dist', 'cli', 'cli.js');
execFileSync(process.execPath, [cli, 'pack', dir, 'dist-electron/infinigram.mcpb'], {
  stdio: ['ignore', 'ignore', 'inherit'],
});
rmSync(dir, { recursive: true, force: true });
