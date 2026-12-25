// Checks everything that can be done on the canvas with a mouse or fingers: node test/gestures.mjs. Build first.
// Each gesture is recorded step by step: what is selected, what moved, the pointer's shape and what an undo gives back.
// The record is compared with test/looks/, and what shows halfway with test/pictures/gestures/. UPDATE=1 saves them.
import assert from 'node:assert';
import { readFileSync, writeFileSync } from 'node:fs';
import { finish, group } from './harness.mjs';
import { comparePicture } from './saved.mjs';
import { box, diagram } from './scenes.mjs';

const at = (id, kind, x, y, w, h, more) => ({ ...box(kind, x, y, w, h, { name: id, ...more }), id });
/** At a zoom of 1 a unit is a pixel. The big box is open, the others are closed. */
const scene = () =>
  diagram(
    [
      at('A', 'service', 60, 100, 160, 100),
      at('B', 'service', 340, 130, 160, 100),
      at('C', 'database', 60, 420, 140, 120),
      at('big', 'app', 560, 80, 560, 420, {
        kids: [
          at('D', 'component', 100, 200, 260, 160),
          at('E', 'component', 620, 220, 260, 160),
          at('F', 'component', 120, 480, 260, 160),
        ],
      }),
      at('words', 'text', 280, 470, 160, 40, { name: 'Some words', fs: 24 }),
      at('note', 'note', 280, 560, 120, 90, { name: 'A note' }),
      at('person', 'actor', 480, 560, 80, 90),
      at('line', 'ink', 620, 560, 200, 80),
    ],
    [
      { id: 'ab', from: 'A', to: 'B', label: 'asks' },
      { id: 'de', from: 'D', to: 'E', label: '' },
      { id: 'ac', from: 'A', to: 'C', label: '', via: [[20, 330]] },
      { id: 'be', from: 'B', to: 'E', label: '', via: [[530, 60]] },
    ],
    1200,
    760,
  );

/** What the page is like now, compared with how the gesture began. New things are called new1, new2. */
const state = () => {
  const { D, S, edge, cam } = __zoom,
    { was, ids } = window.began,
    name = (id) => (was.has(id) ? id : (ids.get(id) ?? (ids.set(id, 'new' + (ids.size + 1)), ids.get(id)))),
    all = (n) => [n, ...n.kids.flatMap(all)],
    now = new Map(
      [
        ...all(D.root).map((n) => {
          const r = [n.x, n.y, n.w, n.h].map((v) => Math.round(v * 10) / 10);
          return [
            n.id,
            `${n.kind} "${n.name}" in ${D.up(n) ? name(D.up(n).id) : '-'} at ${r}${n.fs ? ` size ${n.fs.toFixed(1)}` : ''}${n.pts ? ` with ${n.pts.length > 8 ? 'many' : n.pts.length} numbers` : ''}`,
          ];
        }),
        ...D.edges.map((e) => [
          e.id,
          `arrow ${name(e.from)} to ${name(e.to)}${e.via ? ` through ${e.via.map((v) => v.map(Math.round)).join(' and ')}` : ''}`,
        ]),
      ].filter(Boolean),
    );
  const changed = [...now].filter(([id, v]) => was.get(id) !== v).map(([id, v]) => `${name(id)}: ${v}`),
    gone = [...was.keys()].filter((id) => !now.has(id)).map((id) => `${id}: gone`),
    r = __zoom.rect(D.root),
    box = document.activeElement;
  return [
    `selected ${S.map((n) => name(n.id)).join(' ') || (edge ? 'arrow ' + name(edge.id) : 'nothing')}`,
    `cursor ${document.getElementById('c').style.cursor}`,
    `tool ${document.querySelector('#tools [aria-pressed=true], [id^=t][aria-pressed=true]')?.id}`,
    `root at ${[r.x, r.y, r.w].map(Math.round)}`,
    ...(cam.f === D.root ? [] : [`view held in ${name(cam.f.id)}`]),
    ...(document.getElementById('edit').hidden ? [] : [`typing "${document.getElementById('edit').value}"`]),
    ...(box?.id === 'elabel' ? ['typing the label'] : []),
    ...changed,
    ...gone,
  ];
};
/** Remembers what each thing is like before a gesture. */
const begin = (f) => {
  const { D } = __zoom,
    was = new Map([...D.byId.keys(), ...D.edges.map((e) => e.id)].map((id) => [id, '']));
  window.began = { was, ids: new Map() };
  window.state = eval(f);
  for (const line of window.state()) {
    const [id, ...rest] = line.split(': ');
    if (was.has(id)) was.set(id, rest.join(': '));
  }
  window.start = JSON.stringify(D);
};

const T = 'touch';
/**
 * The gestures. Steps: down, to, up and click with a place, a pair of places [x, y]; a key held with +Key and let go
 * with -Key; 'see' records, and 'picture' also compares what shows. t, m, end and cancel are for fingers.
 */
const GESTURES = {
  'move a closed box': [['down', 140, 150], ['to', 142, 151], 'see', ['to', 180, 300], 'see', ['up']],
  'move, lined up with another box': [['down', 140, 150], ['to', 150, 160], ['to', 143, 183], 'picture', ['up']],
  'move with Alt, not lined up': [
    ['down', 140, 150],
    ['to', 150, 160],
    '+Alt',
    ['to', 143, 183],
    'picture',
    ['up'],
    '-Alt',
  ],
  'move into an open box': [['down', 140, 150], ['to', 300, 300], ['to', 820, 420], 'picture', ['up']],
  'move out of an open box': [['down', 670, 230], ['to', 600, 400], ['to', 420, 400], 'picture', ['up']],
  'move two boxes, and the arrow between them': [
    ['select', 'A', 'C'],
    ['down', 140, 150],
    ['to', 160, 170],
    ['to', 180, 230],
    'picture',
    ['up'],
  ],
  'move words': [['down', 340, 490], ['to', 350, 500], ['to', 390, 540], 'see', ['up']],
  'move a line drawn by hand': [
    ['select', 'line'],
    ['down', 650, 596],
    ['to', 720, 600],
    ['to', 740, 640],
    'picture',
    ['up'],
  ],
  'an open box pans until it is selected': [['down', 1000, 470], ['to', 1010, 480], ['to', 1040, 500], 'see', ['up']],
  'an open box moves once selected': [
    ['select', 'big'],
    ['down', 600, 470],
    ['to', 610, 480],
    ['to', 640, 500],
    'see',
    ['up'],
  ],
  'a box in a selected one moves the selected one': [
    ['select', 'big'],
    ['down', 670, 230],
    ['to', 680, 260],
    ['to', 690, 270],
    'see',
    ['up'],
  ],
  resize: [['select', 'B'], ['down', 500, 230], ['to', 510, 240], ['to', 560, 330], 'picture', ['up']],
  'resize with Shift, keeping its shape': [
    ['select', 'B'],
    ['down', 500, 230],
    '+Shift',
    ['to', 510, 240],
    ['to', 560, 330],
    'see',
    ['up'],
    '-Shift',
  ],
  'resize, never smaller than what is inside': [
    ['select', 'big'],
    ['pan', 300],
    ['down', 820, 500],
    ['to', 700, 400],
    ['to', 600, 100],
    'see',
    ['up'],
  ],
  'resize to almost nothing': [['select', 'B'], ['down', 500, 230], ['to', 400, 200], ['to', 200, 50], 'see', ['up']],
  'resize words': [['select', 'words'], ['down', 440, 510], ['to', 460, 520], ['to', 520, 520], 'see', ['up']],
  'resize an icon': [['select', 'person'], ['down', 560, 650], ['to', 580, 660], ['to', 620, 660], 'see', ['up']],
  'Shift drag selects what is in the frame': [
    '+Shift',
    ['down', 30, 80],
    ['to', 100, 200],
    ['to', 520, 560],
    'picture',
    ['up'],
    '-Shift',
  ],
  'Shift drag in an open box': [
    '+Shift',
    ['down', 580, 160],
    ['to', 700, 300],
    ['to', 800, 480],
    'see',
    ['up'],
    '-Shift',
  ],
  'Shift click adds and takes away': [
    '+Shift',
    ['click', 140, 150],
    'see',
    ['click', 420, 180],
    'see',
    ['click', 140, 150],
    '-Shift',
  ],
  'arrow with the tool': ['a', 'see', ['down', 130, 480], ['to', 200, 400], ['to', 420, 180], 'picture', ['up']],
  'arrow into an open box': ['a', ['down', 420, 180], ['to', 500, 200], ['to', 670, 390], 'see', ['up']],
  'arrow to the box it starts from': ['a', ['down', 140, 150], ['to', 160, 180], ['to', 180, 160], 'picture', ['up']],
  'arrow to empty space makes a box': ['a', ['down', 140, 150], ['to', 160, 250], ['to', 330, 340], 'picture', ['up']],
  'arrow to empty space, straightened': ['a', ['down', 130, 480], ['to', 200, 580], ['to', 145, 690], 'see', ['up']],
  'arrow to empty space, too close': ['a', ['down', 140, 150], ['to', 160, 180], ['to', 240, 210], 'see', ['up']],
  'arrow from an icon to empty space': ['a', ['down', 520, 600], ['to', 540, 650], ['to', 700, 700], 'see', ['up']],
  'arrow tool on the empty canvas pans': ['a', ['down', 300, 300], ['to', 310, 310], ['to', 340, 320], 'see', ['up']],
  'arrow from a dot beside a selected box': [
    ['select', 'B'],
    ['hover', 516, 180],
    'see',
    ['down', 516, 180],
    ['to', 530, 200],
    ['to', 670, 390],
    'picture',
    ['up'],
  ],
  'draw a box': ['b', 'see', ['down', 240, 280], ['to', 260, 290], ['to', 330, 400], 'picture', ['up']],
  'draw a box backwards, in an open one': ['b', ['down', 850, 480], ['to', 840, 400], ['to', 760, 410], 'see', ['up']],
  'draw a box over the edge of an open one': [
    'b',
    ['down', 500, 300],
    ['to', 520, 320],
    ['to', 1000, 480],
    'see',
    ['up'],
  ],
  'draw a box that is too small': ['b', ['down', 240, 280], ['to', 246, 284], ['up']],
  'click with the box tool': ['b', ['click', 140, 150]],
  pen: ['p', 'see', ['down', 240, 280], ['to', 260, 330], ['to', 320, 300], ['to', 330, 380], 'picture', ['up'], 'see'],
  'pen in an open box': ['p', ['down', 780, 300], ['to', 800, 330], ['to', 820, 450], 'see', ['up']],
  'click with the pen': ['p', ['click', 240, 280]],
  text: ['t', 'see', ['click', 240, 300]],
  'text on words changes them': ['t', ['click', 340, 490]],
  'text with a drag': ['t', ['down', 240, 300], ['to', 260, 310], ['to', 280, 330], 'see', ['up']],
  'steer an arrow by its middle': [
    ['pick', 'ac'],
    ['down', 20, 330],
    ['to', 30, 340],
    ['to', 40, 360],
    'picture',
    ['up'],
  ],
  'steer an arrow by its line': [
    ['pick', 'de'],
    ['hover', 813, 330],
    'see',
    ['dot', 'de', 0],
    ['to', 5, 30, 'more'],
    ['to', 5, 50, 'more'],
    'picture',
    ['up'],
  ],
  'steer with Alt': [
    ['pick', 'ac'],
    ['down', 20, 330],
    '+Alt',
    ['to', 30, 340],
    ['to', 141, 331],
    'see',
    ['up'],
    '-Alt',
  ],
  'steer, lined up with an end': [
    ['pick', 'ac'],
    ['down', 20, 330],
    ['to', 30, 340],
    ['to', 138, 331],
    'picture',
    ['up'],
  ],
  'double-click a dot to remove it': [['pick', 'ac'], ['click', 20, 330], 'see', ['click', 20, 330]],
  'double-click a place to pull does nothing': [['pick', 'de'], ['dot', 'de', 0], ['up'], ['dot', 'de', 0], ['up']],
  'click an arrow': [['click', 280, 165]],
  pan: [['down', 300, 350], ['to', 303, 351], 'see', ['to', 320, 360], 'see', ['to', 350, 340], 'see', ['up']],
  'pan with the middle button, over a box': [
    'b',
    ['down', 140, 150, 'middle'],
    ['to', 160, 160],
    ['to', 180, 170],
    'see',
    ['up', 'middle'],
  ],
  'click with the middle button': [
    ['down', 140, 150, 'middle'],
    ['up', 'middle'],
  ],
  'the right button does not drag': [
    ['down', 140, 150, 'right'],
    ['to', 160, 160],
    ['to', 180, 170],
    ['up', 'right'],
    'see',
    'Escape',
  ],
  'pan with Space': [
    '+Space',
    'see',
    ['down', 140, 150],
    ['to', 160, 160],
    ['to', 180, 170],
    'see',
    ['up'],
    'see',
    '-Space',
  ],
  'click a box, then empty space': [['click', 140, 150], 'see', ['click', 300, 350]],
  'click a line drawn by hand': [['click', 650, 596]],
  'click in an open box': [['click', 1000, 470]],
  'double-click words': [
    ['click', 340, 490],
    ['click', 340, 490],
  ],
  'double-click a box': [
    ['click', 140, 150],
    ['click', 140, 150],
    ['wait', 3000],
  ],
  'pointer shapes': [
    ['select', 'A'],
    ['hover', 236, 150],
    'see',
    ['hover', 300, 350],
    'see',
    ['pick', 'ac'],
    ['hover', 20, 330],
    'see',
    ['hover', 300, 350],
  ],
  'choose another tool halfway': [['down', 140, 150], ['to', 160, 200], 'b', ['to', 180, 300], 'see', ['up']],
  'let go of the selection halfway': [['down', 140, 150], ['to', 160, 200], 'Escape', ['to', 180, 300], 'see', ['up']],
  'zoom halfway': [['down', 300, 350], ['to', 320, 360], ['wheel', -100], ['to', 340, 380], 'see', ['up']],
  'right-click a box': [['down', 140, 150, 'right'], ['up', 'right'], 'see', 'Escape'],

  'suggested changes can be looked at, not moved': [
    ['suggest'],
    ['down', 140, 150],
    ['to', 160, 160],
    ['to', 180, 170],
    'see',
    ['up'],
    ['wait', 400],
    ['click', 180, 170],
    'see',
    ['click', 420, 520],
    ['click', 420, 520],
    'see',
    ['wait', 400],
    ['click', 180, 170],
    ['click', 180, 170],
    ['wait', 3000],
    'see',
    ['reject'],
  ],
  'a finger moves a box': [[T, [140, 150]], [T, [150, 170]], [T, [180, 290]], 'see', [T]],
  'a finger holds a corner from further off': [
    ['select', 'B'],
    [T, [516, 245]],
    [T, [530, 260]],
    [T, [570, 330]],
    'see',
    [T],
  ],
  pinch: [
    [T, [300, 350]],
    [T, [300, 350], [500, 350]],
    [T, [280, 340], [540, 370]],
    [T, [250, 330], [600, 380]],
    'see',
    [T, [250, 330]],
    [T, [300, 400]],
    'see',
    [T],
  ],
  'a second finger calls off a move': [
    [T, [140, 150]],
    [T, [180, 200]],
    [T, [200, 300]],
    'see',
    [T, [200, 300], [500, 350]],
    'see',
    [T],
  ],
  'a second finger calls off a line': [
    'p',
    [T, [240, 280]],
    [T, [260, 330]],
    [T, [320, 300]],
    [T, [320, 300], [500, 350]],
    'see',
    [T],
  ],
  'move, interrupted': [[T, [140, 150]], [T, [180, 200]], [T, [820, 420]], 'see', 'cancel'],
  'move with an arrow, interrupted': [
    ['select', 'A', 'C'],
    [T, [140, 150]],
    [T, [180, 200]],
    [T, [200, 230]],
    'see',
    'cancel',
  ],
  'resize, interrupted': [['select', 'B'], [T, [500, 230]], [T, [520, 260]], [T, [560, 300]], 'see', 'cancel'],
  'steer, interrupted': [['pick', 'ac'], [T, [20, 330]], [T, [40, 350]], [T, [50, 370]], 'see', 'cancel'],
  'steer by the line, interrupted': [
    ['pick', 'ab'],
    [T, [250, 165]],
    [T, [255, 200]],
    [T, [260, 230]],
    'see',
    'cancel',
  ],
  'box, interrupted': ['b', [T, [240, 280]], [T, [260, 330]], [T, [330, 400]], 'see', 'cancel'],
  'arrow, interrupted': ['a', [T, [140, 150]], [T, [260, 330]], [T, [420, 180]], 'see', 'cancel'],
  'text, interrupted': ['t', [T, [240, 280]], 'cancel'],
  'tap, interrupted': [[T, [140, 150]], 'cancel'],
};

const file = new URL('./looks/gestures.json', import.meta.url),
  saved = process.env.UPDATE ? {} : JSON.parse(readFileSync(file, 'utf8')),
  record = {};
const names = Object.keys(GESTURES),
  slug = (s) => s.toLowerCase().replace(/[^a-z]+/g, '-');
const run = (some) =>
  group(async ({ p, ok, Z, ctx }) => {
    await p.click('#blib');
    await Z(() => Promise.all([...document.fonts].map((f) => f.load())));
    // On Linux the middle button also pastes whatever text was selected last, on any page.
    await Z(() => addEventListener('paste', (e) => e.stopImmediatePropagation(), true));
    const cdp = await ctx.newCDPSession(p);
    let held = false;
    for (const name of some)
      await ok(name, async () => {
        // An earlier one that failed halfway may have left something held down.
        if (held) {
          await p.mouse.up();
          await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] }).catch(() => {});
          for (const k of ['Shift', 'Alt', 'Space']) await p.keyboard.up(k);
        }
        held = true;
        await Z((d) => {
          document.getElementById('c').focus();
          __zoom.load(d);
          __zoom.look({ f: __zoom.D.root, x: 640, y: 400, k: 1 });
          __zoom.render();
        }, scene());
        await p.mouse.move(640, 720);
        await Z(begin, `(${state})`);
        const lines = [];
        const see = async (what) => {
          await Z(() => __zoom.render());
          lines.push(`${what}: ${(await Z(() => window.state())).join('; ')}`);
        };
        let place = [0, 0],
          fingers = 0;
        for (const step of GESTURES[name]) {
          if (step === 'see' || step === 'picture') {
            await see('then');
            if (step === 'picture')
              await comparePicture(
                p,
                'gestures/' + slug(name),
                await Z(() => (__zoom.render(), document.getElementById('c').toDataURL())),
              );
          } else if (step === 'cancel') {
            await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] });
            fingers = 0;
          } else if (typeof step === 'string')
            await (step[0] === '+'
              ? p.keyboard.down(step.slice(1))
              : step[0] === '-'
                ? p.keyboard.up(step.slice(1))
                : p.keyboard.press(step));
          else {
            const [what, ...a] = step;
            if (what === T) {
              const touchPoints = a.map(([x, y], id) => ({ x, y, id })),
                type = a.length > fingers ? 'touchStart' : a.length < fingers ? 'touchEnd' : 'touchMove';
              await cdp.send('Input.dispatchTouchEvent', { type, touchPoints });
              fingers = a.length;
            } else if (what === 'select') await Z((ids) => __zoom.select(ids.map((i) => __zoom.id(i))), a);
            else if (what === 'pick')
              await Z((id) => (__zoom.select([], __zoom.D.edgeById.get(id)), __zoom.render()), a[0]);
            else if (what === 'hover') await p.mouse.move(...a);
            else if (what === 'dot') {
              place = await Z(([id, i]) => __zoom.dots(__zoom.D.edgeById.get(id))[i].at, a);
              await p.mouse.move(...place);
              await p.mouse.down();
            } else if (what === 'down') {
              await p.mouse.move(a[0], a[1]);
              await p.mouse.down({ button: a[2] ?? 'left' });
            } else if (what === 'to') await p.mouse.move(...(a[2] ? [place[0] + a[0], place[1] + a[1]] : a));
            else if (what === 'up') await p.mouse.up({ button: a[0] ?? 'left' });
            else if (what === 'click') await p.mouse.click(...a);
            else if (what === 'pan') await Z((dx) => __zoom.look({ ...__zoom.cam, x: __zoom.cam.x + dx }), a[0]);
            else if (what === 'suggest') {
              await Z(() => void __zoom.suggest([{ do: 'set', box: '#C', name: 'Archive' }]));
              await p.waitForTimeout(3000);
              await Z(() => __zoom.look({ f: __zoom.D.root, x: 640, y: 400, k: 1 }));
            } else if (what === 'reject') await p.click('#rno');
            else if (what === 'wheel') await p.mouse.wheel(0, a[0]);
            else if (what === 'wait') await p.waitForTimeout(a[0]);
          }
          if (step[0] === T || step === 'cancel') await p.waitForTimeout(20);
        }
        await see('in the end');
        // Stop typing, then take back the one step that it made, if any.
        await Z(() => document.activeElement?.blur());
        await Z(() => document.getElementById('c').focus());
        const same = () => Z(() => JSON.stringify(__zoom.D) === window.start);
        if (await same()) lines.push('nothing changed');
        else {
          await Z(() => __zoom.undo());
          lines.push((await same()) ? 'one undo takes it back' : 'one undo does not take all of it back');
        }
        lines.push(`more to undo: ${await Z(() => !document.getElementById('undo').disabled)}`);
        await p.keyboard.press('v');
        await p.waitForTimeout(400); // so that the next click is not a double-click
        record[name] = lines;
        held = false;
        if (!process.env.UPDATE) assert.deepEqual(lines, saved[name]);
      });
  });
await Promise.all([0, 1, 2, 3].map((k) => run(names.filter((_, i) => i % 4 === k))));
if (process.env.UPDATE)
  writeFileSync(file, JSON.stringify(Object.fromEntries(names.map((n) => [n, record[n]])), null, 1) + '\n');
await finish();
