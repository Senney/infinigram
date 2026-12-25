// Everything around the canvas: toolbar, shapes, outline, properties, find, menus and the text box for typing on the canvas.
import { removeDot, setVia, toUnits, type Dot } from './bend';
import { countLinks, forgetPlaces, listTree, openFind, outline, reveal, search, toggle, tour } from './browse';
import { fly, frame, isFitted, look as lookFrom, space, stop, view } from './camera';
import { excalidrawIcons, pictureAsset, readFile } from './convert';
import {
  align,
  duplicate,
  freeSpot,
  group,
  hooks,
  levelAbove,
  make,
  paintWith,
  place,
  remove,
  sizeText,
  stack,
  tidy,
  toClip,
  type Align,
} from './edit';
import { here, rect } from './geometry';
import { COLORS, KINDS, LIBRARY, isLeaf, plural, type LibraryItem } from './library';
import type { Box, Edge, End, Kind, Op, Shape } from './model';
import { endsOf, linksOf } from './links';
import { ICONS, typing } from './paint';
import { change, guard, onChange, select, store } from './store';
import { P } from './theme';
import { $, clamp, el, mod, prefs, uid } from './util';

const canvas = $<HTMLCanvasElement>('c');
export const field = (id: string) => $<HTMLInputElement>(id);

const SVG = 'http://www.w3.org/2000/svg';
export function glyph(d: string) {
  const s = document.createElementNS(SVG, 'svg'),
    p = document.createElementNS(SVG, 'path');
  s.setAttribute('viewBox', '0 0 24 24');
  s.setAttribute('class', 'glyph');
  s.setAttribute('aria-hidden', 'true');
  const at = {
    d,
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1.75',
    'stroke-linecap': 'round',
    'stroke-linejoin': 'round',
  };
  for (const [k, v] of Object.entries(at)) p.setAttribute(k, v);
  s.append(p);
  return s;
}

let toastTimer = 0;
export function toast(text: string) {
  $('toast').textContent = text;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => ($('toast').hidden = true), 4500);
}

// ---------- tools ----------
export type Tool = 'v' | 'b' | 'a' | 't' | 'p';
const TOOLS: [Tool, string, string][] = [
  ['v', 'Move', 'mouse-pointer-2'],
  ['b', 'Box', 'square'],
  ['a', 'Arrow', 'move-right'],
  ['t', 'Text', 'type'],
  ['p', 'Pen', 'pencil'],
];
export const ui = { tool: 'v' as Tool, wheelPans: prefs.get('zoom-wheel') === 'pan' };
export const isTool = (k: string): k is Tool => TOOLS.some(([t]) => t === k);
export function setTool(t: Tool) {
  ui.tool = t;
  for (const [k] of TOOLS) $('t' + k).setAttribute('aria-pressed', String(k === t));
  canvas.style.cursor = t === 'v' ? 'default' : t === 't' ? 'text' : 'crosshair';
  hint();
}
function hint() {
  const { S } = store;
  const tools: Partial<Record<Tool, string>> = {
    b: 'Drag inside any box, at any depth, to draw a new one.',
    a: 'Drag from one box to another.',
    t: 'Click where the text should go.',
    p: 'Draw freehand, at any depth. Press V when done.',
  };
  const { edge } = store;
  $('hint').textContent =
    tools[ui.tool] ??
    (S.length > 1
      ? 'Drag to move them together.'
      : S.length
        ? 'Pull a dot to draw an arrow. Double-click to zoom in.'
        : edge
          ? 'Pull the line to steer it.' + (edge.via ? ' Double-click a dot to remove it.' : '')
          : ui.wheelPans
            ? `Scroll to pan, pinch or ${mod}scroll to zoom. Double-click to fly in.`
            : 'Scroll to zoom, drag to pan, double-click to fly in.');
}

// ---------- typing straight onto the canvas ----------
type Typing = { n: Box } | { n?: undefined; p: Box; x: number; y: number; fs: number };
let editing: Typing | null = null;
export const editBox = $<HTMLTextAreaElement>('edit');
const grow = () => {
  editBox.style.height = 'auto';
  editBox.style.height = editBox.scrollHeight + 4 + 'px';
};
function openEdit(what: Typing, x: number, y: number, w: number, px: number, text: string) {
  editing = what;
  typing.open = true;
  typing.n = what.n ?? null;
  editBox.hidden = false;
  editBox.value = text;
  Object.assign(editBox.style, { left: x + 'px', top: y + 'px', width: w + 'px', fontSize: px + 'px' });
  grow();
  editBox.focus();
  editBox.select();
  view.draw();
}
export function rename(n: Box) {
  const r = rect(n),
    x = clamp(r.x, 8, view.W - 140);
  if (n.kind === 'text') {
    const px = clamp((n.fs! * r.w) / n.w, 14, 60);
    return openEdit({ n }, x - 8, clamp(r.y, 64, view.H - 140) - 4, Math.max(r.w + px * 2, 160), px, n.name);
  }
  if (n.kind !== 'ink')
    openEdit(
      { n },
      x,
      clamp(r.y + (n.kind === 'note' ? 0 : Math.min(r.h * 0.2, 60)), 64, view.H - 140),
      clamp(r.w, 160, 420),
      16,
      n.name,
    );
}
export function typeAt(p: Box, x: number, y: number) {
  const s = space(p);
  openEdit({ p, x: (x - s.x) / s.k, y: (y - s.y) / s.k - 10 / s.k, fs: 20 / s.k }, x - 8, y - 16, 260, 20, '');
}
export function closeEdit(keep: boolean) {
  if (!editing) return;
  const e = editing,
    t = editBox.value.replace(/\s+$/, '');
  editing = null;
  typing.open = false;
  typing.n = null;
  editBox.hidden = true;
  view.draw();
  if (!keep) return;
  if (e.n) {
    const { n } = e;
    if (!store.D.byId.has(n.id) || t === n.name) return;
    if (!t && n.kind === 'text') {
      select(n);
      return remove();
    }
    change([{ t: 'set', id: n.id, v: n.kind === 'text' ? { name: t, ...sizeText(t, n.fs!) } : { name: t } }]);
  } else if (t) {
    const n = make('text', { name: t, x: e.x, y: e.y, ...sizeText(t, e.fs) });
    change([{ t: 'add', p: e.p.id, n }]);
    select(n);
  }
}

// ---------- properties ----------
const ENDS: [End, string][] = [
  ['none', 'Nothing'],
  ['arrow', 'Arrow'],
  ['open', 'Open arrow'],
  ['triangle', 'Inherits (triangle)'],
  ['diamond', 'Made of (diamond)'],
  ['one', 'Exactly one'],
  ['zero-one', 'None or one'],
  ['many', 'One or many'],
  ['zero-many', 'None, one or many'],
];
const put = (id: string, v: string) => {
  if (field(id).value !== v) field(id).value = v;
};
export function refresh() {
  const { S, edge, D } = store,
    n = S.length === 1 ? S[0] : null,
    leafy = !!n && isLeaf(n.kind);
  $<HTMLButtonElement>('undo').disabled = !store.past.length;
  $<HTMLButtonElement>('redo').disabled = !store.future.length;
  $('panel').hidden = !(S.length || edge);
  $('one').hidden = !n || leafy;
  $('arrow').hidden = !edge;
  $('many').hidden = S.length < 2;
  $('count').textContent = S.length + ' things selected';
  if (n && !leafy) {
    put('fname', n.name);
    put('fkind', n.kind);
    put('fdesc', n.desc);
    put('fcode', n.code);
  }
  if (edge) {
    const { tail, head } = endsOf(edge),
      [a, b] = D.ends(edge);
    put('elabel', edge.label ?? '');
    $('eauto').hidden = !edge.via;
    put('eline', edge.dash ? '1' : '');
    put('etail', tail);
    put('ehead', head);
    $('etailfor').textContent = `At ${a.name || 'the start'}`;
    $('eheadfor').textContent = `At ${b.name || 'the end'}`;
  }
  const links = n ? linksOf(D, n) : [];
  $('blinks').hidden = !links.length;
  $('blinks').textContent = countLinks(links);
  $('fly').hidden = $('bicon').hidden = !n || leafy;
  $('bdup').hidden = $('bgroup').parentElement!.hidden = !!edge;
  $('bgroup').textContent = n?.kind === 'group' && n.kids.length ? 'Remove this boundary' : 'Wrap in a box';
  const c = (edge ?? S[0])?.color ?? '';
  for (const b of $('swatches').children as HTMLCollectionOf<HTMLElement>)
    b.setAttribute('aria-pressed', String(b.dataset.c === c));
  if ($('menu').hidden || document.activeElement !== $('dname')) field('dname').value = D.root.name;
  hint();
}
export function swatches() {
  $('swatches').replaceChildren(
    ...['', ...Object.keys(COLORS)].map((c) => {
      const b = el('button', { type: 'button', title: c || 'Default', onclick: () => paintWith(c) });
      b.dataset.c = c;
      b.style.background = c ? P.fill[c] : P.white;
      b.setAttribute('aria-label', c || 'Default colour');
      return b;
    }),
  );
}

// ---------- shapes ----------
let iconFor: Box | null = null; // set while picking an icon for an existing box
export const picking = () => !!iconFor;
const nice = (s: string) => (s[0].toUpperCase() + s.slice(1)).replace(/-/g, ' ');
type Tile = LibraryItem;
const picture = (i: Tile) => (i.src ? el('img', { src: i.src, alt: '' }) : glyph(ICONS[i.icon ?? '']?.[0] ?? ''));

function tile(item: Tile) {
  const b = el('button', { type: 'button', title: item.name }, picture(item), item.name);
  let dragged = false;
  b.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    const x0 = e.clientX,
      y0 = e.clientY;
    let ghost: HTMLElement | null = null;
    b.setPointerCapture(e.pointerId);
    const move = (e: PointerEvent) => {
      if (!ghost && Math.hypot(e.clientX - x0, e.clientY - y0) > 6 && !iconFor)
        document.body.append((ghost = el('div', { id: 'ghost' }, picture(item))));
      if (ghost) {
        ghost.style.left = e.clientX + 'px';
        ghost.style.top = e.clientY + 'px';
      }
    };
    const end = (e: PointerEvent) => {
      b.removeEventListener('pointermove', move);
      b.removeEventListener('pointerup', end);
      b.removeEventListener('pointercancel', end);
      if (!ghost) return;
      ghost.remove();
      dragged = true;
      setTimeout(() => (dragged = false));
      if (e.type === 'pointerup' && document.elementFromPoint(e.clientX, e.clientY) === canvas) {
        stop();
        place(item, e.clientX, e.clientY);
        canvas.focus();
      }
    };
    b.addEventListener('pointermove', move);
    b.addEventListener('pointerup', end);
    b.addEventListener('pointercancel', end);
  });
  b.onclick = () => {
    if (dragged) return;
    if (iconFor) {
      const n = iconFor;
      setIconFor(null);
      if (store.D.byId.has(n.id))
        change([{ t: 'set', id: n.id, v: { icon: item.img ? undefined : item.icon, img: item.img } }]);
      return;
    }
    stop();
    place(item, ...freeSpot());
    if (view.W <= 900) showSide(null);
  };
  return b;
}
export function listShapes() {
  if ($('lib').hidden) return;
  const q = field('lq').value.trim().toLowerCase(),
    out: Node[] = [];
  const section = (title: string, items: Tile[]) => {
    if (items.length) out.push(el('h3', { textContent: title }), el('div', { className: 'tiles' }, ...items.map(tile)));
  };
  if (iconFor) {
    const n = iconFor;
    out.push(
      el('p', { textContent: `Pick an icon for ${n.name || 'this box'}.` }),
      el('button', {
        textContent: 'No icon',
        onclick: () => {
          setIconFor(null);
          change([{ t: 'set', id: n.id, v: { icon: undefined, img: undefined } }]);
        },
      }),
    );
  }
  section(
    'Your icons',
    Object.entries(store.D.assets)
      .filter(([, a]) => !q || a.name.toLowerCase().includes(q))
      .map(([img, a]) => ({
        name: a.name,
        img,
        src: a.src,
        kind: 'component',
        shape: 'icon',
        ratio: clamp((a.ratio ?? 1) + 0.25, 0.5, 1.8),
      })),
  );
  if (!iconFor)
    for (const [title, list] of LIBRARY)
      section(
        title,
        list
          .filter((i) => !q || i[0].toLowerCase().includes(q))
          .map(([name, icon, kind, shape, color, ratio]) => ({
            name,
            icon,
            kind: kind as Kind,
            shape: (shape || undefined) as Shape | undefined,
            color,
            ratio,
            plain: title === 'Basics' || title === 'Code and logic',
          })),
      );
  if (q || iconFor) {
    const hits: [number, string][] = [];
    for (const k in ICONS) {
      const s = k === q ? 0 : k.startsWith(q) ? 1 : k.includes(q) ? 2 : ICONS[k][1].includes(q) ? 3 : 9;
      if (s < 9) hits.push([s, k]);
    }
    hits.sort((a, b) => a[0] - b[0]);
    section(
      'Icons',
      hits.slice(0, 90).map(([, k]) => ({ name: nice(k), icon: k, kind: 'component', shape: 'icon', ratio: 1 })),
    );
    if (hits.length > 90) out.push(el('p', { textContent: `${hits.length - 90} more. Type more to narrow it down.` }));
  } else
    out.push(
      el('button', {
        textContent: 'Add your own…',
        title: 'SVG, pictures, or an Excalidraw library',
        onclick: () => $('iconfile').click(),
      }),
    );
  if (!out.length) out.push(el('p', { textContent: 'Nothing matches that.' }));
  $('shapes').replaceChildren(...out);
}
export function setIconFor(n: Box | null) {
  iconFor = n;
  field('lq').value = '';
  if (n) showSide('lib');
  listShapes();
}
export async function addIcons(files: File[], at?: [number, number]) {
  if (store.truth) return guard.blocked();
  let n = 0;
  for (const f of files)
    try {
      if (/\.excalidrawlib$/i.test(f.name)) {
        const list = excalidrawIcons(await readFile(f, 'readAsText'));
        change(list.map((v): Op => ({ t: 'asset', id: uid(), v })));
        n += list.length;
      } else if (/^image\//.test(f.type) || /\.svg$/i.test(f.name)) {
        const v = await pictureAsset(f),
          id = uid();
        if (at)
          place(
            {
              name: v.name,
              kind: 'component',
              shape: 'icon',
              img: id,
              asset: v,
              ratio: clamp((v.ratio ?? 1) + 0.25, 0.5, 1.8),
            },
            at[0] + n * 30,
            at[1] + n * 30,
          );
        else change([{ t: 'asset', id, v }]);
        n++;
      } else throw new Error(`${f.name} is not a picture, an icon library, a database schema or a diagram.`);
    } catch (err) {
      toast((err as Error).message);
    }
  if (!n) return;
  if (view.W > 900 || !at) showSide('lib');
  listShapes();
  if (!at) toast(`Added ${n} ${plural('icon', n)} to Your icons.`);
}

// ---------- the panel on the left ----------
export function showSide(which: 'lib' | 'tree' | null) {
  const fitted = view.cam && isFitted();
  $('lib').hidden = which !== 'lib';
  $('tree').hidden = which !== 'tree';
  $('blib').setAttribute('aria-expanded', String(which === 'lib'));
  $('btree').setAttribute('aria-expanded', String(which === 'tree'));
  if (which !== 'lib') iconFor = null;
  const was = view.inset;
  view.inset = which && view.W > 900 ? 276 : 0;
  if (which === 'lib') listShapes();
  if (which === 'tree') {
    reveal(here());
    listTree();
  }
  if (fitted && was !== view.inset) lookFrom(frame(store.D.root));
  else view.draw();
}

// ---------- right-click ----------
export function copySelection(cut = false) {
  const c = toClip();
  if (!c) return;
  navigator.clipboard.writeText(c).then(
    () => {
      if (cut) remove();
    },
    () => toast(`Copying was blocked. Use ${mod}C instead.`),
  );
}
/** The menu for a right-click. */
export function contextMenu(x: number, y: number, dot: Dot | null = null) {
  const { S, edge } = store,
    n = S.length === 1 ? S[0] : null,
    items: ([string, string, () => void] | null)[] = [];
  if (n && !isLeaf(n.kind))
    items.push([
      'Zoom in',
      'Enter',
      () => {
        stop();
        select([]);
        void fly(n);
      },
    ]);
  if (n && n.kind !== 'ink') items.push(['Rename', 'F2', () => rename(n)]);
  if (S.length)
    items.push(
      ['Copy', mod + 'C', () => copySelection()],
      ['Duplicate', mod + 'D', duplicate],
      null,
      [n?.kind === 'group' && n.kids.length ? 'Remove this boundary' : 'Wrap in a box', mod + 'G', group],
      ['Bring to front', ']', () => stack(true)],
      ['Send to back', '[', () => stack(false)],
    );
  if (!edge && (S.length !== 1 || n?.kids.length))
    items.push([S.length > 1 ? 'Tidy these' : 'Tidy this level', 'Shift+T', tidy]);
  if (!S.length && !edge)
    items.push(
      ['Select everything here', mod + 'A', () => select(here().kids)],
      [
        'Fit everything',
        '0',
        () => {
          stop();
          void fly(store.D.root);
        },
      ],
      ['Add a level above', '', levelAbove],
    );
  if (edge && dot)
    items.push(
      dot.solid
        ? ['Remove this point', '', () => removeDot(edge, dot.i)]
        : ['Add a point here', '', () => setVia(edge, (edge.via ?? []).toSpliced(dot.i, 0, toUnits(edge, dot.at)))],
    );
  if (edge?.via) items.push(['Automatic path', '', () => setVia(edge, undefined)]);
  if (edge) items.push(['Swap direction', '', () => swapEdge(edge)]);
  if (S.length || edge) items.push(null, ['Delete', 'Del', remove]);
  $('ctx').replaceChildren(
    ...items.map((i) => {
      if (!i) return el('hr');
      const b = el(
        'button',
        {
          type: 'button',
          onclick: () => {
            toggle('ctx', false);
            canvas.focus();
            i[2]();
          },
        },
        i[0],
        el('kbd', { textContent: i[1] }),
      );
      b.setAttribute('role', 'menuitem');
      return b;
    }),
  );
  toggle('ctx', true);
  const b = $('ctx').getBoundingClientRect();
  Object.assign($('ctx').style, {
    left: Math.min(x, innerWidth - b.width - 8) + 'px',
    top: Math.min(y, innerHeight - b.height - 8) + 'px',
  });
}
function swapEdge(e: Edge) {
  const { tail, head } = endsOf(e);
  change([
    { t: 'eset', id: e.id, v: { from: e.to, to: e.from, tail, head, heads: undefined, via: e.via?.toReversed() } },
  ]);
}

const ALIGN: [Align, string, string][] = [
  ['left', 'Left edges', 'align-start-vertical'],
  ['center', 'Centres, side to side', 'align-center-vertical'],
  ['right', 'Right edges', 'align-end-vertical'],
  ['across', 'Space evenly across', 'align-horizontal-space-between'],
  ['top', 'Top edges', 'align-start-horizontal'],
  ['middle', 'Centres, up and down', 'align-center-horizontal'],
  ['bottom', 'Bottom edges', 'align-end-horizontal'],
  ['down', 'Space evenly down', 'align-vertical-space-between'],
];
const KEYS: [string, string][] = [
  ['V B A T P', 'Move, box, arrow, text, pen'],
  ['Double-click', 'Fly into a box'],
  ['Esc', 'Deselect, then step out one level'],
  ['Enter', 'Zoom into the selection'],
  ['F2', 'Rename'],
  ['Shift+T', 'Tidy this level'],
  [mod + 'K', 'Find'],
  [`${mod}Z / ${mod}Shift+Z`, 'Undo / redo'],
  [mod + 'C / X / V', 'Copy, cut, paste'],
  [mod + 'D', 'Duplicate'],
  [mod + 'G', 'Wrap in a box'],
  ['[ / ]', 'Send to back, bring to front'],
  [mod + 'S / O / N', 'Save, open, new'],
  ['Shift+drag', 'Select several'],
  ['Pull a line', 'Steer it, once it is selected'],
  ['Space+drag', 'Pan from anywhere'],
  ['Arrow keys', 'Nudge, or pan'],
  ['+  −  0', 'Zoom in, out, fit all'],
];

export function initPanels() {
  hooks.toast = toast;
  hooks.rename = outline.rename = rename;
  onChange((what) => {
    if (what === 'load') {
      forgetPlaces();
      iconFor = null;
    }
    refresh();
    listTree();
    if (what === 'load') listShapes();
  });
  $('tools').append(
    ...TOOLS.map(([k, name, icon]) => {
      const b = el(
        'button',
        { id: 't' + k, title: `${name} (${k.toUpperCase()})`, onclick: () => setTool(k) },
        glyph(ICONS[icon][0]),
        el('span', { textContent: name }),
      );
      b.setAttribute('aria-label', name);
      return b;
    }),
  );
  $('aligns').append(
    ...ALIGN.map(([how, title, icon]) => {
      const b = el('button', { title, onclick: () => align(how) }, glyph(ICONS[icon]?.[0] ?? ''));
      b.setAttribute('aria-label', title);
      return b;
    }),
  );
  $('fkind').append(
    ...Object.entries(KINDS)
      .filter(([k]) => !isLeaf(k as Kind))
      .map(([k, v]) => new Option(v, k)),
  );
  for (const id of ['etail', 'ehead']) $(id).append(...ENDS.map(([k, v]) => new Option(v, k)));
  $('keylist').append(...KEYS.flatMap(([a, b]) => [el('dt', { textContent: a }), el('dd', { textContent: b })]));

  for (const [id, key] of [
    ['fname', 'name'],
    ['fdesc', 'desc'],
    ['fcode', 'code'],
    ['fkind', 'kind'],
  ] as const)
    $(id).addEventListener('input', () => {
      const n = store.S[0];
      if (n) change([{ t: 'set', id: n.id, v: { [key]: field(id).value } }], n.id + key);
    });
  $('elabel').addEventListener('input', () => {
    const e = store.edge;
    if (e) change([{ t: 'eset', id: e.id, v: { label: field('elabel').value } }], e.id + 'l');
  });
  $('eline').onchange = () =>
    change([{ t: 'eset', id: store.edge!.id, v: { dash: field('eline').value ? 1 : undefined } }]);
  for (const id of ['etail', 'ehead'])
    $(id).onchange = () =>
      change([
        {
          t: 'eset',
          id: store.edge!.id,
          v: { tail: field('etail').value as End, head: field('ehead').value as End, heads: undefined },
        },
      ]);
  $('eauto').onclick = () => store.edge && setVia(store.edge, undefined);
  $('eswap').onclick = () => store.edge && swapEdge(store.edge);
  $('dname').addEventListener('input', () =>
    change([{ t: 'set', id: store.D.root.id, v: { name: field('dname').value } }], 'dname'),
  );
  for (const id of ['fname', 'elabel'])
    $(id).addEventListener('keydown', (e) => {
      if (e.key === 'Enter') canvas.focus();
    });

  editBox.addEventListener('blur', () => closeEdit(true));
  editBox.addEventListener('input', grow);
  editBox.addEventListener('keydown', (e) => {
    e.stopPropagation();
    const multi = !editing?.n || isLeaf(editing.n.kind);
    if (e.key === 'Escape') {
      closeEdit(false);
      canvas.focus();
    } else if (e.key === 'Enter' && !(multi && e.shiftKey)) {
      e.preventDefault();
      closeEdit(true);
      canvas.focus();
    }
  });

  $('blib').onclick = () => showSide($('lib').hidden ? 'lib' : null);
  $('btree').onclick = () => showSide($('tree').hidden ? 'tree' : null);
  $('blinks').onclick = () => showSide('tree');
  $('btidy').onclick = tidy;
  $('bmenu').onclick = () => toggle('menu');
  $('bfind').onclick = openFind;
  $('lq').oninput = listShapes;
  $('q').oninput = search;
  $('find').onsubmit = (e) => {
    e.preventDefault();
    $('hits').querySelector('button')?.click();
  };
  $('iconfile').onchange = () => {
    void addIcons([...field('iconfile').files!]);
    field('iconfile').value = '';
  };
  $('del').onclick = remove;
  $('bdup').onclick = duplicate;
  $('bgroup').onclick = group;
  $('bicon').onclick = () => setIconFor(store.S[0]);
  $('fly').onclick = () => {
    const n = store.S[0];
    stop();
    select([]);
    void fly(n);
  };
  $('home').onclick = () => {
    stop();
    void fly(store.D.root);
  };
  $('kclose').onclick = () => $<HTMLDialogElement>('keys').close();
  const menu = (id: string, f: () => void) =>
    ($(id).onclick = () => {
      toggle('menu', false);
      f();
    });
  menu('mabove', levelAbove);
  menu('mtour', () => void tour());
  menu('mimport', () => $('iconfile').click());
  menu('mkeys', () => $<HTMLDialogElement>('keys').showModal());
  field('mwheel').value = ui.wheelPans ? 'pan' : 'zoom';
  $('mwheel').onchange = () => {
    ui.wheelPans = field('mwheel').value === 'pan';
    prefs.set('zoom-wheel', field('mwheel').value);
    hint();
  };
}
