// Picks the version for a build. A stable version raises the newest stable one by a patch, minor or major step.
// A dev version is the next patch with "-dev." and a time in milliseconds, such as 0.4.5-dev.1798192800000. That puts it
// after stable 0.4.4 and before 0.4.5. Tags have a "v" in front.
// Usage: node build/next-version.ts dev|patch|minor|major <time in ms> v0.4.0 v0.4.1 ...
import { pathToFileURL } from 'node:url';

const STEPS = ['major', 'minor', 'patch'];
const newestStable = (tags: string[]) =>
  tags
    .map((t) => /^v(\d+)\.(\d+)\.(\d+)$/.exec(t)?.slice(1).map(Number))
    .filter((v) => !!v)
    .sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2])
    .at(-1) ?? [0, 0, 0];

export function nextVersion(kind: string, time: number, tags: string[]) {
  const dev = kind === 'dev',
    step = STEPS.indexOf(dev ? 'patch' : kind);
  if (step < 0) throw new Error(`"${kind}" is not dev, patch, minor or major`);
  if (dev) {
    if (!Number.isSafeInteger(time) || time <= 0) throw new Error('A dev version needs a time in milliseconds');
    // Running a build again adds what is missing to its release, even if a stable version came out in between.
    const same = tags.find((t) => t.startsWith('v') && t.endsWith('-dev.' + time));
    if (same) return same.slice(1);
  }
  const next = newestStable(tags)
    .map((n, i) => (i < step ? n : i === step ? n + 1 : 0))
    .join('.');
  return dev ? `${next}-dev.${time}` : next;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [kind, time, ...tags] = process.argv.slice(2);
  console.log(nextVersion(kind, Number(time), tags));
}
