// Checks where arrows and their labels go, and what a click on them finds: node test/arrows.mjs. Build first.
// It goes through the diagrams in test/corpus/ and compares with test/looks/. UPDATE=1 saves how it is now.
import assert from 'node:assert';
import { readFileSync } from 'node:fs';
import { finish, group } from './harness.mjs';
import { compare, compareList } from './saved.mjs';

const read = (name) => JSON.parse(readFileSync(new URL(`./corpus/${name}.izd`, import.meta.url), 'utf8'));
const fonts = (p) => p.evaluate(() => Promise.all([...document.fonts].map((f) => f.load())));
/** Every place to look from: a box, and how much closer than when it fills the window. */
const STOPS = {
  'system-overview': [
    ['root', 1],
    ['root', 1.7],
    ['root', 2.6],
    ['zone', 1],
    ['lending', 0.7],
    ['lending', 1],
    ['due', 1],
    ['db', 0.8],
    ['t1', 1],
  ],
  'busy-arrows': [
    ['root', 1],
    ['root', 2],
    ['a', 0.4],
    ['wall', 0.5],
    ['f', 0.3],
    ['l7', 0.2],
  ],
  'deep-nesting': [
    ['root', 1],
    ['d1', 1],
    ['d2', 1.3],
    ['d5', 0.8],
  ],
  database: [
    ['root', 1],
    ['root', 2.2],
    ['root', 5],
  ],
};
const stand = (p, [id, closer]) =>
  p.evaluate(
    ([id, closer]) => {
      __zoom.go(id);
      __zoom.look({ ...__zoom.cam, k: __zoom.cam.k * closer });
      __zoom.render();
    },
    [id, closer],
  );
/** What is under a grid of points, as one letter for each: the arrow, or a dot for none. */
const under = (p) =>
  p.evaluate(() => {
    const ids = [...new Set(__zoom.D.edges.map((e) => e.id))],
      out = [];
    for (let y = 60; y < 740; y += 8) {
      let row = '';
      for (let x = 4; x < 1276; x += 8) {
        const { edge } = __zoom.at(x, y);
        row += edge ? String.fromCharCode(65 + (ids.indexOf(edge) % 58)) : '.';
      }
      out.push(row.replace(/\.+$/, ''));
    }
    return out;
  });
const dots = (p) =>
  p.evaluate(() =>
    __zoom.D.edges.slice(0, 40).map((e) => {
      __zoom.select([], e);
      __zoom.render();
      const list = __zoom.dots(e).map((d) => `${d.solid ? 'point' : 'pull'} ${d.i} at ${d.at.map(Math.round)}`);
      return `${e.id}: ${list.join('; ')}`;
    }),
  );

await Promise.all([
  ...Object.entries(STOPS).map(([name, stops]) =>
    group(async ({ p, ok }) => {
      await fonts(p);
      await p.click('#blib');
      await p.evaluate((d) => __zoom.load(d), read(name));
      for (const [i, stop] of stops.entries()) {
        const at = `arrows-${name}-${i + 1}`;
        await ok(`${name} from ${stop.join(' at ')}: paths, labels, clicks and dots`, async () => {
          await stand(p, stop);
          compare(at, await p.evaluate(() => (__zoom.select([]), __zoom.render(), __zoom.svg())));
          compareList(at + '-clicks', await under(p));
          compareList(at + '-dots', await dots(p));
        });
      }
    }),
  ),
  group(async ({ p, ok, Z }) => {
    await fonts(p);
    await p.click('#blib');
    const open = async () => {
      await p.evaluate((d) => __zoom.load(d), read('system-overview'));
      await stand(p, ['root', 1]);
    };
    const edits = [
      { do: 'add', in: '#zone', name: 'Archive', type: 'Database', key: 'a', near: '#search' },
      { do: 'connect', from: '#search', to: 'a', label: 'keeps old titles in' },
      { do: 'set', box: '#site', description: 'Now also on phones' },
      { do: 'move', box: '#fines', in: '#search' },
      { do: 'set_arrow', arrow: 'e8', label: 'adds later' },
      { do: 'delete', box: '#desk' },
    ];
    // New things get a random id, which only shows in the order of things.
    await ok('suggested changes are marked, and the marks go when they are hidden or rejected', async () => {
      await open();
      const before = await Z(() => __zoom.svg());
      await Z((e) => void __zoom.suggest(e), edits);
      await p.waitForTimeout(2500);
      await stand(p, ['root', 1]);
      compare('suggested', await Z(() => __zoom.svg()));
      await stand(p, ['zone', 1]);
      compare('suggested-inside', await Z(() => __zoom.svg()));
      await p.click('#rshow');
      await stand(p, ['root', 1]);
      assert.notEqual(await Z(() => __zoom.svg()), before); // framed above the bar that is still there
      await p.click('#rno');
      await stand(p, ['root', 1]);
      assert.equal(await Z(() => __zoom.svg()), before);
    });
    await ok('a picture for an AI app leaves the view and the selection of the person alone', async () => {
      await open();
      await Z(() => (__zoom.select(__zoom.id('lending')), __zoom.render()));
      const state = () =>
          Z(() => {
            const { f, ...at } = __zoom.cam;
            return JSON.stringify([f.id, at, __zoom.S.map((n) => n.id), __zoom.rect(__zoom.id('due'))]);
          }),
        canvas = () => Z(() => (__zoom.render(), document.getElementById('c').toDataURL())),
        was = [await state(), await canvas()];
      const one = await Z(() => __zoom.picture('zone'));
      assert.deepEqual([await state(), await canvas()], was);
      // The same picture, whatever the person looks at or has selected.
      await Z(() => (__zoom.go('due'), __zoom.select([], __zoom.D.edges[4])));
      assert.equal(await Z(() => __zoom.picture('zone')), one);
    });
    await ok('the exported SVG leaves out what is selected, and leaves it selected', async () => {
      await open();
      const plain = await Z(() => __zoom.svg());
      await Z(() => __zoom.select(__zoom.id('zone')));
      assert.equal(await Z(() => __zoom.svg()), plain);
      assert.equal(await Z(() => __zoom.S[0].id), 'zone');
    });
    await ok('an arrow can be clicked where it is right after a change, a move, an undo and a zoom', async () => {
      await open();
      // The middle of the places on the canvas where a click would find this arrow.
      const find = (id) =>
        Z((id) => {
          const c = document.getElementById('c').getBoundingClientRect(),
            spots = [];
          for (let y = 60; y < 740; y += 3)
            for (let x = 4; x < 1276; x += 3) if (__zoom.at(x, y).edge === id) spots.push([c.x + x, c.y + y]);
          return spots[spots.length >> 1];
        }, id);
      const check = async (id) => {
        await p.waitForTimeout(420); // not a double-click
        await Z(() => (__zoom.select([]), __zoom.render()));
        const spot = await find(id);
        assert(spot, `${id} is nowhere to be clicked`);
        await p.mouse.click(...spot);
        assert.equal(await Z(() => __zoom.edge?.id), id);
      };
      await check('e1');
      await Z(() => __zoom.change([{ t: 'set', id: 'reader', v: { y: 200 } }]));
      await check('e1');
      await Z(() => __zoom.undo());
      await check('e1');
      await p.mouse.move(300, 300);
      await p.mouse.wheel(0, -120);
      await check('e2');
    });
  }),
]);
await finish();
