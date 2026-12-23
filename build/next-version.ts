// Picks the version for a release: the one in package.json if it is ahead of every release so far, or else the newest
// release with its last number raised by one. Usage: node build/next-version.ts v0.4.0 v0.4.1 ...
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

type Version = [number, number, number];
const parse = (v: string) => /^v?(\d+)\.(\d+)\.(\d+)$/.exec(v)?.slice(1).map(Number) as Version | undefined;
const order = (a: Version, b: Version) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

export function nextVersion(wanted: string, tags: string[]) {
  const now = parse(wanted);
  if (!now) throw new Error(`"${wanted}" in package.json is not a version like 1.2.3`);
  const newest = tags
    .map(parse)
    .filter((v) => !!v)
    .sort(order)
    .at(-1);
  if (!newest || order(now, newest) > 0) return now.join('.');
  return [newest[0], newest[1], newest[2] + 1].join('.');
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href)
  console.log(nextVersion(JSON.parse(readFileSync('package.json', 'utf8')).version, process.argv.slice(2)));
