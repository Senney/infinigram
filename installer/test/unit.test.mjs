// What can be checked of the installer scripts on any computer:
// node --test installer/test/unit.test.mjs installer/test/version.test.mjs
import assert from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { inflateRawSync } from 'node:zlib';
import { flavour, isRelease } from '../flavour.mjs';
import { ALLOWED, checked, choose, libraries, notices, shortNotice } from '../licences.mjs';
import { infoPlist } from '../mac.mjs';
import { zip } from '../zip.mjs';

const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), 'utf8');

test('a preview shares no name with the released app', () => {
  const release = flavour(true),
    preview = flavour(false);
  for (const key of ['name', 'setup', 'dmg', 'progid', 'bundle', 'appMutex', 'updateMutex'])
    assert.notEqual(preview[key].toLowerCase(), release[key].toLowerCase(), key);
  assert(isRelease({ INFINIGRAM_RELEASE: '1' }) && !isRelease({}) && !isRelease({ INFINIGRAM_RELEASE: 'true' }));
});

// What the installer and settings of the Electron app (0.4) called things. Copies installed by it, and by every release
// since, know the app by these names, so a release has to keep them.
test('a release keeps the names that installed copies know', () => {
  const { name, progid, updateMutex, setup, dmg, bundle } = flavour(true);
  assert.deepEqual(
    { name, progid, updateMutex, setup, dmg, bundle },
    {
      name: 'Infinigram',
      progid: 'Infinigram.izd',
      updateMutex: 'InfinigramUpdate',
      setup: 'Infinigram-Setup',
      dmg: 'Infinigram',
      bundle: 'app.infinigram',
    },
  );
  const nsi = read('installer/windows.nsi');
  assert(nsi.includes('!define UNKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${NAME}"'));
  assert(nsi.includes('InstallDir "$LOCALAPPDATA\\Programs\\${NAME}"'));
});

test('the program and the installer mean the same mutex and folder', () => {
  const running = read('crates/desk/src/running/mutex.rs'),
    settings = read('crates/desk/src/files/settings.rs');
  for (const release of [true, false]) {
    const kind = flavour(release);
    assert(running.includes(`"${kind.appMutex.replace('\\', '\\\\')}"`), kind.appMutex);
    assert(settings.includes(`"${kind.name}"`), kind.name);
  }
});

test('licences that are not on the list are refused', () => {
  assert.deepEqual(choose('MIT'), ['MIT']);
  assert.deepEqual(choose('Apache-2.0 OR MIT'), ['MIT']);
  assert.deepEqual(choose('MIT/Apache-2.0'), ['MIT']);
  assert.deepEqual(choose('GPL-3.0 OR Apache-2.0'), ['Apache-2.0']);
  assert.deepEqual(choose('(MIT OR Apache-2.0) AND Unicode-3.0'), ['MIT', 'Unicode-3.0']);
  assert.deepEqual(choose('Apache-2.0 WITH LLVM-exception'), ['Apache-2.0']);
  for (const bad of ['GPL-3.0', 'MIT AND GPL-2.0-only', 'MPL-2.0', 'LGPL-2.1 OR GPL-2.0', '', 'MIT OR', '(MIT'])
    assert.equal(choose(bad), null, bad);
  assert.equal(choose(undefined), null);
  assert(!ALLOWED.some((l) => /GPL|MPL|EPL|CDDL|SSPL/.test(l)));
  const gpl = { name: 'x', version: '1.0.0', license: 'GPL-3.0' };
  assert.throws(() => checked([gpl]), /x 1\.0\.0: GPL-3\.0/);
});

test('the notice names every library in the program', () => {
  const target = 'x86_64-pc-windows-msvc';
  const list = libraries('infinigram-app', [target]);
  assert(list.length > 100);
  assert(!list.some((p) => p.name.startsWith('infinigram') || p.name === 'embed-resource'));
  const text = notices('infinigram-app', [target]);
  for (const p of list) assert(text.includes(`${p.name} ${p.version}`), p.name);
  assert(text.includes('Permission is hereby granted'));
});

test('the notice in an exported page is short and stays inside its comment', () => {
  const text = shortNotice('infinigram-page', 'wasm32-unknown-unknown');
  assert(text.includes('serde_json') && text.includes('Permission is hereby granted'));
  assert(text.length < 6000, `${text.length}`);
  assert(!/--!?>/.test(text));
});

test("the Mac app's Info.plist", () => {
  const release = infoPlist(flavour(true), '1.2.3');
  assert.match(release, /<key>CFBundleIdentifier<\/key>\s*<string>app\.infinigram<\/string>/);
  assert.match(release, /<key>NSHighResolutionCapable<\/key>\s*<true\/>/);
  assert.match(release, /<string>izd<\/string>/);
  assert.match(release, /<key>LSHandlerRank<\/key>\s*<string>Default<\/string>/);
  assert(!release.includes('LSFileQuarantineEnabled'));
  const preview = infoPlist(flavour(false), '1.2.3-dev.4');
  assert.match(preview, /<string>app\.infinigram\.rustpreview<\/string>/);
  assert.match(preview, /<key>LSHandlerRank<\/key>\s*<string>Alternate<\/string>/);
});

test('the zip holds what it was given', () => {
  const data = Buffer.from('program '.repeat(100));
  const bytes = zip([['Setup 1.exe', data]]);
  assert.equal(bytes.readUInt32LE(0), 0x04034b50);
  const name = bytes.readUInt16LE(26),
    size = bytes.readUInt32LE(18);
  assert.equal(bytes.toString('utf8', 30, 30 + name), 'Setup 1.exe');
  assert.deepEqual(inflateRawSync(bytes.subarray(30 + name, 30 + name + size)), data);
  assert.equal(bytes.readUInt32LE(bytes.length - 22), 0x06054b50);
});
