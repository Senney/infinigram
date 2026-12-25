import { expect, test } from 'vitest';
import { newer, newest, readRelease, REPO } from '../electron/release';

const sha = 'a'.repeat(64),
  asset = (name: string, more = {}) => ({
    name,
    size: 5,
    digest: 'sha256:' + sha,
    browser_download_url: `${REPO}/releases/download/v0.5.0/${name}`,
    ...more,
  });
const release = (...assets: object[]) => ({ tag_name: 'v0.5.0', assets });

test('versions are compared as numbers', () => {
  expect(newer('0.4.10', '0.4.9')).toBe(true);
  expect(newer('v1.0.0', '0.9.9')).toBe(true);
  expect(newer('0.4.1', '0.4.1')).toBe(false);
  expect(newer('0.4.9', '0.5.0')).toBe(false);
  expect(newer('nightly', '0.4.0')).toBe(false);
});
test('dev versions are compared by version, then by time', () => {
  expect(newer('0.4.5-dev.1798192800000', '0.4.5-dev.1798192799000')).toBe(true);
  expect(newer('0.4.5-dev.1798192799000', '0.4.5-dev.1798192800000')).toBe(false);
  expect(newer('0.5.1-dev.1', '0.4.5-dev.2')).toBe(true);
});
test('stable and dev versions never replace each other', () => {
  expect(newer('0.4.5-dev.2', '0.4.4')).toBe(false);
  expect(newer('0.5.0', '0.4.5-dev.2')).toBe(false);
  const at = (v: string, prerelease: boolean) => ({ tag_name: 'v' + v, prerelease, assets: [] }),
    list = [at('0.5.1-dev.4', true), at('0.6.0', true), at('0.5.0', false), at('0.4.5-dev.3', true)];
  expect(newest(list, 'linux', '0.4.4')?.version).toBe('0.5.0');
  expect(newest(list, 'linux', '0.4.5-dev.2')?.version).toBe('0.5.1-dev.4');
  expect(newest([list[2]], 'linux', '0.4.5-dev.2')).toBeNull();
});
test('picks the file for the computer', () => {
  const r = release(asset('Infinigram-0.5.0.dmg'), asset('Infinigram-Setup-0.5.0.exe'));
  expect(readRelease(r, 'win32').file).toMatchObject({ name: 'Infinigram-Setup-0.5.0.exe', sha256: sha });
  expect(readRelease(r, 'darwin').file?.name).toBe('Infinigram-0.5.0.dmg');
  expect(readRelease(r, 'linux')).toEqual({ version: '0.5.0', page: `${REPO}/releases/tag/v0.5.0` });
});
test('refuses files without a checksum or from somewhere else', () => {
  const name = 'Infinigram-Setup-0.5.0.exe';
  expect(readRelease(release(asset(name, { digest: null })), 'win32').file).toBeUndefined();
  const elsewhere = { browser_download_url: 'https://example.com/' + name };
  expect(readRelease(release(asset(name, elsewhere)), 'win32').file).toBeUndefined();
});
test('refuses an answer that is not a release', () => {
  expect(() => readRelease({ message: 'rate limit' }, 'win32')).toThrow();
  expect(() => readRelease({ tag_name: 'v1/../../x' }, 'win32')).toThrow();
  expect(() => readRelease({ tag_name: 'v1.0.0-dev.1/../x' }, 'win32')).toThrow();
});

test('a release without a file for this system does not count', () => {
  const at = (v: string, ...names: string[]) => ({
      tag_name: 'v' + v,
      assets: names.map((n) => asset(n, { browser_download_url: `${REPO}/releases/download/v${v}/${n}` })),
    }),
    list = [
      at('0.5.10', 'Infinigram-0.5.10.dmg'),
      at('0.5.9', 'Infinigram-0.5.9.dmg', 'Infinigram-Setup-0.5.9.exe'),
      at('0.5.8', 'Infinigram-Setup-0.5.8.exe'),
    ];
  expect(newest(list, 'darwin', '0.5.0')?.version).toBe('0.5.10');
  expect(newest(list, 'win32', '0.5.0')?.version).toBe('0.5.9');
  expect(newest(list, 'linux', '0.5.0')?.version).toBe('0.5.10');
  expect(newest([list[0]], 'win32', '0.5.0')).toBeNull();
  expect(newest([{ ...list[1], draft: true }, list[2]], 'win32', '0.5.0')?.version).toBe('0.5.8');
  expect(() => newest({ message: 'rate limit' }, 'win32', '0.5.0')).toThrow();
});
