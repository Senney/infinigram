import { expect, test } from 'vitest';
import { newer, readRelease, REPO } from '../electron/release';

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
