// Reads what GitHub says about the releases. No Electron code, so that it can be tested by itself.
export const REPO = 'https://github.com/Senney/infinigram';
export const PER_PAGE = 100;
export const FEED = `https://api.github.com/repos/Senney/infinigram/releases?per_page=${PER_PAGE}`;

export interface Release {
  version: string;
  /** The page people can download it from. */
  page: string;
  /** The file for this computer, if there is one. */
  file?: { name: string; url: string; size: number; sha256: string };
}

/** 1.2.3 is a stable version, and 1.2.4-dev.1798192800000 a dev version made after it. */
const parse = (v: string) =>
  /^v?(\d+)\.(\d+)\.(\d+)(?:-dev\.(\d+))?$/
    .exec(v)
    ?.slice(1)
    .filter((n) => n !== undefined)
    .map(Number);
/** Stable and dev versions never count as newer than each other, so that nobody is moved from one kind to the other. */
export function newer(a: string, b: string) {
  const x = parse(a),
    y = parse(b);
  if (!x || !y || x.length !== y.length) return false;
  const i = x.findIndex((n, i) => n !== y[i]);
  return i >= 0 && x[i] > y[i];
}

const NAMES: Record<string, (version: string) => string> = {
  win32: (v) => `Infinigram-Setup-${v}.exe`,
  darwin: (v) => `Infinigram-${v}.dmg`,
};
/**
 * The newest release for this computer, of the same kind (stable or dev) as the `current` version. A release can have files for only one system, for a while or for good, and then it
 * does not count on the other. Nothing is built for Linux, so there every release counts.
 */
export function newest(data: unknown, platform: string, current: string, from?: string): Release | null {
  if (!Array.isArray(data)) throw new Error('GitHub gave an answer that could not be read.');
  const kind = parse(current)?.length;
  let best: Release | null = null;
  for (const r of data) {
    const v = r && !r.draft && parse(String(r.tag_name));
    // A stable version that is marked as a pre-release on GitHub is held back.
    if (!v || v.length !== kind || (r.prerelease && v.length === 3)) continue;
    const release = readRelease(r, platform, from);
    if ((release.file || !NAMES[platform]) && (!best || newer(release.version, best.version))) best = release;
  }
  return best;
}

/** Files are only accepted from `from`, and only with a checksum. */
export function readRelease(data: unknown, platform: string, from = REPO + '/releases/download/'): Release {
  const r = data as { tag_name?: unknown; assets?: Record<string, unknown>[] },
    version = String(r?.tag_name ?? '').replace(/^v/, '');
  if (!parse(version)) throw new Error('GitHub gave an answer that could not be read.');
  const release: Release = { version, page: `${REPO}/releases/tag/v${version}` },
    name = NAMES[platform]?.(version),
    a = name && Array.isArray(r.assets) ? r.assets.find((a) => a?.name === name) : undefined;
  if (!name || !a) return release;
  const url = String(a.browser_download_url),
    sha256 = /^sha256:([0-9a-f]{64})$/.exec(String(a.digest))?.[1],
    size = Number(a.size);
  if (sha256 && size > 0 && url.startsWith(from)) release.file = { name, url, size, sha256 };
  return release;
}
