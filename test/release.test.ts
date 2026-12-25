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
  expect(newest(list, 'darwin')?.version).toBe('0.5.10');
  expect(newest(list, 'win32')?.version).toBe('0.5.9');
  expect(newest(list, 'linux')?.version).toBe('0.5.10');
  expect(newest([list[0]], 'win32')).toBeNull();
  expect(newest([{ ...list[1], draft: true }, list[2]], 'win32')?.version).toBe('0.5.8');
  expect(() => newest({ message: 'rate limit' }, 'win32')).toThrow();
});
