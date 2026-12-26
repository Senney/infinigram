// Builds the program and its installer: node installer/build.mjs [--target <triple>] [--out <folder>] [--skip-page]
//   [--updater]
// On Windows that is Infinigram's Setup .exe, on a Mac a universal .app in a .dmg. On Linux it makes the Windows one,
// with mingw-w64 and NSIS 3.
// --updater also builds the program that installer/test/update.mjs needs.
//
// INFINIGRAM_RELEASE=1 makes the real app; otherwise it is a preview, which installs beside it (see flavour.mjs).
// INFINIGRAM_VERSION sets the version, such as 1.2.3 or 1.2.3-dev.456; a release must have exactly its tag's.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { flavour, isRelease } from './flavour.mjs';
import { notices } from './licences.mjs';
import { makeMac, OLDEST } from './mac.mjs';
import { zip } from './zip.mjs';

const here = path.dirname(fileURLToPath(import.meta.url)),
  root = path.resolve(here, '..');
const { values: asked } = parseArgs({
  options: {
    target: { type: 'string' },
    out: { type: 'string' },
    'skip-page': { type: 'boolean' },
    updater: { type: 'boolean' },
  },
});
const out = path.resolve(asked.out ?? path.join(here, 'dist'));
const release = isRelease(),
  kind = flavour(release);
const run = (command, args, options = {}) =>
  execFileSync(command, args, { cwd: root, stdio: ['ignore', 'inherit', 'inherit'], ...options });

const metadata = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: root, encoding: 'utf8' }),
);
const version = (
  process.env.INFINIGRAM_VERSION || metadata.packages.find((p) => p.name === 'infinigram-app').version
).replace(/^v/, '');
if (!/^\d+\.\d+\.\d+(-dev\.\d+)?$/.test(version)) throw new Error(`Not a version that can be released: ${version}`);

const mac = asked.target ? asked.target.includes('apple') : process.platform === 'darwin';
const targets = mac
  ? ['aarch64-apple-darwin', 'x86_64-apple-darwin']
  : [asked.target ?? (process.platform === 'win32' ? 'x86_64-pc-windows-msvc' : 'x86_64-pc-windows-gnu')];

// The parts of the exported page go into the program.
if (!asked['skip-page']) run(process.execPath, [path.join(root, 'crates/page/build.mjs')]);

const env = { ...process.env, INFINIGRAM_VERSION: version, MACOSX_DEPLOYMENT_TARGET: OLDEST };
if (release) env.INFINIGRAM_RELEASE = '1';
else delete env.INFINIGRAM_RELEASE;
// With the C runtime inside, the program needs no Visual C++ runtime on the computer.
env.CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static';
// Both kinds of Mac in one go, so that neither waits for the other.
const each = targets.flatMap((target) => ['--target', target]);
run('cargo', ['build', '--release', '-p', 'infinigram-app', '--bin', 'infinigram', ...each], { env });
const programs = targets.map((target) => {
  const name = target.includes('windows') ? 'infinigram.exe' : 'infinigram';
  return path.join(metadata.target_directory, target, 'release', name);
});
// The same way as the app, so that the libraries are not built twice.
if (asked.updater) {
  const target = mac && process.arch === 'x64' ? targets[1] : targets[0];
  run('cargo', ['build', '--release', '-p', 'infinigram-desk', '--example', 'update', '--target', target], { env });
  const file = target.includes('windows') ? 'update.exe' : 'update';
  mkdirSync(out, { recursive: true });
  copyFileSync(path.join(metadata.target_directory, target, 'release', 'examples', file), path.join(out, file));
}

const work = path.join(out, release ? 'work-release' : 'work-preview');
rmSync(work, { recursive: true, force: true });
const stage = path.join(work, 'files');
mkdirSync(stage, { recursive: true });
copyFileSync(path.join(root, 'LICENSES.txt'), path.join(stage, 'LICENSES.txt'));
const extra = [];
if (targets[0].endsWith('windows-gnu')) {
  // mingw-w64's runtime is linked in, and its licence asks for its notice.
  const file = '/usr/share/doc/mingw-w64-common/copyright';
  extra.push(['The mingw-w64 runtime', readFileSync(file, 'utf8').trim()]);
}
writeFileSync(path.join(stage, 'THIRD-PARTY-LICENSES.txt'), notices('infinigram-app', targets, extra));

const made = [];
if (mac) {
  const dmg = path.join(out, `${kind.dmg}-${version}.dmg`);
  const app = makeMac({
    kind,
    version,
    programs,
    files: ['LICENSES.txt', 'THIRD-PARTY-LICENSES.txt'].map((f) => path.join(stage, f)),
    icon: path.join(root, 'assets/icon.png'),
    work: path.join(work, 'mac'),
    dmg,
  });
  console.log(`app: ${app}`);
  made.push(dmg);
} else {
  copyFileSync(programs[0], path.join(stage, `${kind.name}.exe`));
  const setup = path.join(out, `${kind.setup}-${version}.exe`);
  const defines = {
    NAME: kind.name,
    VERSION: version,
    NUMBERS: version.split('-')[0],
    PROGID: kind.progid,
    APPMUTEX: kind.appMutex,
    UPDATEMUTEX: kind.updateMutex,
    STAGE: stage,
    OUTFILE: setup,
    ICON: path.join(root, 'assets/icon.ico'),
    ...(release ? { RELEASE: '1' } : {}),
  };
  run('makensis', ['-V2', ...Object.entries(defines).map(([k, v]) => `-D${k}=${v}`), path.join(here, 'windows.nsi')]);
  made.push(setup);
}
// Some ways of getting a file to someone refuse an .exe, so the preview comes zipped too.
if (!release) {
  const [installer] = made;
  const zipped = installer.replace(/\.(exe|dmg)$/, '.zip');
  writeFileSync(zipped, zip([[path.basename(installer), readFileSync(installer)]]));
  made.push(zipped);
}
const mb = (f) => `${(statSync(f).size / 1e6).toFixed(1)} MB`;
console.log(`\n${kind.name} ${version} for ${targets.join(' and ')}`);
for (const f of [...programs, ...made]) console.log(`  ${mb(f).padStart(8)}  ${f}`);
