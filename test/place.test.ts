import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterAll, expect, test } from 'vitest';
import { placePage } from '../electron/place';

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'place-')),
  at = (n: string) => path.join(dir, n),
  html = (t: string) => `<meta name="generator" content="Infinigram">${t}`;
afterAll(() => fs.rmSync(dir, { recursive: true, force: true }));

test('without a path, picks a free name in the folder', async () => {
  expect(await placePage(html('1'), 'Shop', dir)).toBe(at('Shop.html'));
  expect(await placePage(html('2'), 'Shop', dir)).toBe(at('Shop (2).html'));
  expect(fs.readFileSync(at('Shop.html'), 'utf8')).toBe(html('1'));
});
test('replaces only an earlier export, and only when told to', async () => {
  await placePage(html('old'), '', dir, at('a.html'));
  await expect(placePage(html('new'), '', dir, at('a.html'))).rejects.toThrow(/already exists. Set replace/);
  await placePage(html('new'), '', dir, at('a.html'), true);
  expect(fs.readFileSync(at('a.html'), 'utf8')).toBe(html('new'));
  fs.writeFileSync(at('mine.html'), 'my own page');
  await expect(placePage(html('x'), '', dir, at('mine.html'), true)).rejects.toThrow(/left alone/);
  expect(fs.readFileSync(at('mine.html'), 'utf8')).toBe('my own page');
});
test('refuses other kinds of files, relative and network paths, and missing folders', async () => {
  const refuse = (p: string, why: RegExp) => expect(placePage(html(''), '', dir, p)).rejects.toThrow(why);
  await refuse(at('run.bat'), /end in .html/);
  await refuse('page.html', /full path/);
  await refuse('\\\\server\\share\\page.html', /network/);
  await refuse('//server/share/page.html', /network/);
  await refuse(at('nowhere/page.html'), /no folder/);
});
