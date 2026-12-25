import { expect, test } from 'vitest';
import { nextVersion } from '../build/next-version';
import { newer } from '../electron/release';

const T = 1798192800000,
  tags = ['v0.4.9', 'v0.4.10', 'v0.4.0', 'v0.4.11-dev.1798100000000', 'notes'];

test('a stable version raises the newest stable one by the chosen step, in number order', () => {
  expect(nextVersion('patch', T, tags)).toBe('0.4.11');
  expect(nextVersion('minor', T, tags)).toBe('0.5.0');
  expect(nextVersion('major', T, tags)).toBe('1.0.0');
});
test('a dev version comes after the newest stable one, and after earlier dev versions', () => {
  expect(nextVersion('dev', T, tags)).toBe(`0.4.11-dev.${T}`);
  expect(newer(nextVersion('dev', T, tags), '0.4.11-dev.1798100000000')).toBe(true);
  expect(nextVersion('dev', T, [...tags, 'v0.5.0'])).toBe(`0.5.1-dev.${T}`);
});
test('running a dev build again keeps its version', () => {
  expect(nextVersion('dev', T, [...tags, `v0.4.11-dev.${T}`, 'v0.5.0'])).toBe(`0.4.11-dev.${T}`);
});
test('refuses anything else', () => {
  expect(() => nextVersion('', T, tags)).toThrow();
  expect(() => nextVersion('dev', NaN, tags)).toThrow();
});
