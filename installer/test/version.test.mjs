// The versions that builds are given: node --test installer/test/version.test.mjs
// Which of two versions is newer is the app's business, and tested in crates/desk/tests/update.rs.
import assert from 'node:assert';
import { test } from 'node:test';
import { nextVersion } from '../next-version.mjs';

const T = 1798192800000,
  tags = ['v0.4.9', 'v0.4.10', 'v0.4.0', 'v0.4.11-dev.1798100000000', 'notes'];

test('a stable version raises the newest stable one by the chosen step, in number order', () => {
  assert.equal(nextVersion('patch', T, tags), '0.4.11');
  assert.equal(nextVersion('minor', T, tags), '0.5.0');
  assert.equal(nextVersion('major', T, tags), '1.0.0');
});
test('a dev version comes after the newest stable one, and after earlier dev versions', () => {
  assert.equal(nextVersion('dev', T, tags), `0.4.11-dev.${T}`);
  assert.equal(nextVersion('dev', T, [...tags, 'v0.5.0']), `0.5.1-dev.${T}`);
});
test('running a dev build again keeps its version', () => {
  assert.equal(nextVersion('dev', T, [...tags, `v0.4.11-dev.${T}`, 'v0.5.0']), `0.4.11-dev.${T}`);
});
test('refuses anything else', () => {
  assert.throws(() => nextVersion('', T, tags));
  assert.throws(() => nextVersion('dev', NaN, tags));
});
// What had been released when the app was rewritten. Installed copies only take a higher version of their own kind.
test('the versions after the last of the Electron app are higher than all of its', () => {
  const released = ['v0.4.0', 'v0.4.4', 'v0.4.5-dev.1798225256000', 'v0.4.5-dev.1798228431000'];
  const later = 1798228431000 + 60_000;
  assert.equal(nextVersion('patch', later, released), '0.4.5');
  assert.equal(nextVersion('dev', later, released), `0.4.5-dev.${later}`);
});
