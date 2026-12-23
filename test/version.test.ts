import { expect, test } from 'vitest';
import { nextVersion } from '../build/next-version';

test('the first release uses the version in package.json', () => {
  expect(nextVersion('0.4.0', [])).toBe('0.4.0');
});
test('later pushes raise the last number, in number order', () => {
  expect(nextVersion('0.4.0', ['v0.4.0'])).toBe('0.4.1');
  expect(nextVersion('0.4.0', ['v0.4.10', 'v0.4.9', 'v0.4.0', 'notes'])).toBe('0.4.11');
});
test('a higher version in package.json is used as it is', () => {
  expect(nextVersion('0.5.0', ['v0.4.7'])).toBe('0.5.0');
});
test('never goes back below the newest release', () => {
  expect(nextVersion('0.4.0', ['v0.5.2'])).toBe('0.5.3');
});
