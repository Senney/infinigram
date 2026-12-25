// Checks that what is drawn stays the same: node test/looks.mjs [folder for screenshots]. Build first.
// The drawing of each scene is compared with the one in test/looks/. After a change that is meant to show, run it with
// UPDATE=1 and read through what changed in those files.
import { finish, group } from './harness.mjs';
import { compare } from './saved.mjs';
import * as scenes from './scenes.mjs';

/** Draws a scene with a unit as big as a pixel times the zoom, starting at its top left corner. */
const draw = async (p, scene, W, H, zoom = 1) => {
  await p.setViewportSize({ width: W, height: H });
  await p.waitForTimeout(150);
  return p.evaluate(
    ([d, k]) => {
      __zoom.load(d);
      const c = document.getElementById('c').getBoundingClientRect();
      __zoom.look({ f: __zoom.D.root, x: (c.width / 2 - 20) / k, y: (c.height / 2 - 20) / k, k });
      __zoom.render();
      return __zoom.svg();
    },
    [scene, zoom],
  );
};
const ready = (p) => p.evaluate(() => Promise.all([...document.fonts].map((f) => f.load())));

await Promise.all([
  group(async ({ p, ok, shot }) => {
    await ready(p);
    for (const theme of ['light', 'dark'])
      await ok(`every type of box, plain, with an icon, coloured and with long text (${theme})`, async () => {
        await p.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
        await p.waitForTimeout(100);
        const svg = await draw(p, scenes.kinds(), 1260, 2720);
        await shot('kinds-' + theme);
        compare('kinds-' + theme, svg);
      });
  }),
  group(async ({ p, ok, shot }) => {
    await ready(p);
    await ok('every type of box as it opens', async () => {
      const svg = await draw(p, scenes.opening(), 3900, 5700);
      await shot('opening');
      compare('opening', svg);
    });
  }),
  group(async ({ p, ok, shot }) => {
    await ready(p);
    await ok('every shape, plain, with an icon, coloured and opening', async () => {
      const svg = await draw(p, scenes.shapes(), 2020, 2420);
      await shot('shapes');
      compare('shapes', svg);
    });
    await ok('arrows to every side of every shape', async () => {
      const svg = await draw(p, scenes.meeting(), 2560, 1260);
      await shot('meeting');
      compare('meeting', svg);
    });
  }),
]);
await finish();
