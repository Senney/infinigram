import { expect, test } from 'vitest';
import { Diagram, type DiagramData } from '../src/model';
import { page, type Viewer } from '../src/page';

const viewer: Viewer = { script: 'go()', hash: 'HASH', style: 'b{}', body: '<i></i>', licenses: 'notice' };
const diagram = (name: string, over = {}) =>
  new Diagram({
    root: { id: 'root', kind: 'system', name, desc: '', code: '', x: 0, y: 0, w: 1000, h: 600, kids: [], ...over },
  } as DiagramData);

test('text in a diagram cannot break out of the page', () => {
  const name = '</script></title><script>bad()</script><!--';
  const html = page(diagram(name), viewer, '');
  expect(html).not.toContain('<script>bad');
  expect(html.match(/<script/g)).toHaveLength(2);
  const data = /id="diagram">(.*?)<\/script>/s.exec(html)![1];
  expect(JSON.parse(data).root.name).toBe(name);
});
test('only the icons and pictures in use go into the page', () => {
  const kid = { id: 'a', kind: 'service', name: 'A', x: 0, y: 0, w: 10, h: 10, kids: [], icon: 'server', img: 'mine' };
  const D = diagram('Shop', { kids: [kid] });
  D.assets = { mine: { name: 'Mine', src: 'data:1' }, other: { name: 'Other', src: 'data:2' } };
  const { icons, assets } = JSON.parse(/id="diagram">(.*?)<\/script>/s.exec(page(D, viewer, ''))![1]);
  expect(Object.keys(icons)).toEqual(['server']);
  expect(Object.keys(assets)).toEqual(['mine']);
});
