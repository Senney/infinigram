// Finds the release that a new version updates from: the newest one of the same kind, dev or stable, that is older and
// has a file for this system. Prints its tag and the file's name, or nothing when there is none.
// Usage: node installer/previous.mjs <version> .exe|.dmg < lines of "<tag> <file> <file> ..."
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

/** The last versions made with Electron. The test of an update only knows the Rust app. */
const ELECTRON = ['0.4.4', '0.4.5-dev.1798228431000'];

const parse = (v) => /^(\d+)\.(\d+)\.(\d+)(?:-dev\.(\d+))?$/.exec(v)?.slice(1).map(Number);
const isDev = (v) => v.includes('-dev.');
const compare = (a, b) => {
  const [x, y] = [parse(a), parse(b)],
    i = [0, 1, 2, 3].find((n) => x[n] !== y[n] && !(Number.isNaN(x[n]) && Number.isNaN(y[n])));
  return i === undefined ? 0 : x[i] - y[i];
};

export function previous(version, end, lines) {
  const [oldest] = ELECTRON.filter((v) => isDev(v) === isDev(version));
  return (
    lines
      .map((l) => l.trim().split(/\s+/))
      .map(([tag, ...files]) => ({ tag, version: tag.slice(1), file: files.find((f) => f.endsWith(end)) }))
      .filter((r) => r.file && r.tag.startsWith('v') && parse(r.version) && isDev(r.version) === isDev(version))
      .filter((r) => compare(r.version, version) < 0 && compare(r.version, oldest) > 0)
      .sort((a, b) => compare(a.version, b.version))
      .at(-1) ?? null
  );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [version, end] = process.argv.slice(2);
  const found = previous(version, end, readFileSync(0, 'utf8').split('\n').filter(Boolean));
  if (found) console.log(found.tag, found.file);
}
