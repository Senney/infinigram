// Checks the Mac disk images: what is in them, the signature, both kinds of chip, and that the app inside starts (never
// showing its window) and answers over MCP from within the bundle. Its settings go to a folder of its own.
// Usage: node rust/installer/test/mac.mjs <preview.dmg> <release.dmg> [folder for screenshots]
import assert from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { flavour } from '../flavour.mjs';
import { mcpClient, ok, pictured, reached, wait } from './lib.mjs';

const [previewDmg, releaseDmg, shots] = process.argv.slice(2).map((p) => path.resolve(p));
assert(previewDmg && releaseDmg, 'Give the preview and the release disk image.');
// Short, as the path of the app's socket in it may be 104 bytes long at most.
const tmp = fs.mkdtempSync('/tmp/m-');
if (shots) fs.mkdirSync(shots, { recursive: true });
const run = (command, args) => execFileSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const children = [];

async function check(dmg, release) {
  const kind = flavour(release),
    version = new RegExp(`^${kind.dmg}-(.+)\\.dmg$`).exec(path.basename(dmg))[1],
    mount = path.join(tmp, `${kind.dmg}-dmg`),
    app = path.join(tmp, `${kind.dmg}-apps`, `${kind.name}.app`);
  run('hdiutil', ['attach', dmg, '-nobrowse', '-readonly', '-mountpoint', mount]);
  try {
    assert.equal(fs.readlinkSync(path.join(mount, 'Applications')), '/Applications');
    run('ditto', [path.join(mount, `${kind.name}.app`), app]);
  } finally {
    run('hdiutil', ['detach', mount, '-force']);
  }
  const contents = path.join(app, 'Contents'),
    program = path.join(contents, 'MacOS', kind.name),
    plist = path.join(contents, 'Info.plist'),
    value = (key) => run('plutil', ['-extract', key, 'raw', '-o', '-', plist]).trim();
  run('codesign', ['--verify', '--deep', '--strict', app]);
  run('lipo', [program, '-verify_arch', 'arm64', 'x86_64']);
  run('plutil', ['-lint', plist]);
  assert.equal(value('CFBundleIdentifier'), kind.bundle);
  assert.equal(value('CFBundleExecutable'), kind.name);
  assert.equal(value('CFBundleShortVersionString'), version);
  assert.equal(value('NSHighResolutionCapable'), 'true');
  assert.equal(value('CFBundleDocumentTypes.0.LSHandlerRank'), release ? 'Default' : 'Alternate');
  assert(!fs.readFileSync(plist, 'utf8').includes('LSFileQuarantineEnabled'));
  for (const file of ['icon.icns', 'LICENSES.txt', 'THIRD-PARTY-LICENSES.txt'])
    assert(fs.statSync(path.join(contents, 'Resources', file)).size > 0, file);
  assert.equal(run(program, ['--version']).trim(), version);
  ok(`${kind.name}: the disk image holds a signed app for both kinds of Mac`);

  const home = path.join(tmp, release ? 'r' : 'p');
  fs.mkdirSync(home);
  const env = { ...process.env, HOME: home };
  const shot = path.join(shots ?? tmp, `${release ? 'release' : 'preview'}-mac.png`);
  const window = spawn(program, ['--hidden', `--shot=${shot}`], { env, stdio: ['ignore', 'ignore', 'inherit'] });
  const server = spawn(program, ['mcp'], { env, stdio: ['pipe', 'pipe', 'inherit'] });
  children.push(window, server);
  await reached(await mcpClient(server));
  await pictured(shot);
  assert(fs.existsSync(path.join(home, 'Library/Application Support', kind.name)));
  ok(`${kind.name}: the app in the bundle starts, draws itself, and answers over MCP`);
  window.kill('SIGKILL');
  server.kill('SIGKILL');
  await wait(500);
}

try {
  await check(previewDmg, false);
  await check(releaseDmg, true);
} catch (e) {
  console.error('FAIL', e.stack ?? e.message);
  process.exitCode = 1;
} finally {
  for (const child of children) child.kill('SIGKILL');
  fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit();
