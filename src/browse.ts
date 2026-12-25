// Finding your way around: outline, breadcrumbs, find and the tour. Used by the editor and by exported pages, so nothing here changes the diagram.
import { fly, frame, stop, view } from './camera';
import { here } from './geometry';
import { isLeaf, isRow, labelOf } from './kinds';
import { plural } from './library';
import { linksOf, type Link, type Way } from './links';
import { UNIT, type Box } from './model';
import { select, store, up } from './store';
import { $, el } from './util';

// ---------- outline ----------
const expanded = new Set<string>();
/** Set by the editor. Without it, names in the outline cannot be changed. */
export const outline = { rename: null as ((n: Box) => void) | null };
export const reveal = (n: Box) => {
  for (let q: Box | null = n; q; q = up(q)) expanded.add(q.id);
};
let treeQueued = 0;
export function listTree() {
  if ($('tree').hidden || treeQueued) return;
  treeQueued = requestAnimationFrame(() => {
    treeQueued = 0;
    const out: Node[] = [],
      at = here(),
      MAX = 400;
    const row = (n: Box, depth: number) => {
      const kids = n.kids.filter((k) => !isLeaf(k.kind)),
        open = expanded.has(n.id);
      const twist = el('button', {
        className: 'twist',
        textContent: kids.length ? (open ? '▾' : '▸') : '',
        tabIndex: -1,
        onclick: () => {
          if (!expanded.delete(n.id)) expanded.add(n.id);
          listTree();
        },
      });
      if (kids.length) twist.setAttribute('aria-label', (open ? 'Close ' : 'Open ') + n.name);
      const name = el(
        'button',
        {
          className: 'name',
          title: n.name,
          onclick: () => {
            stop();
            select(n);
            void fly(n);
          },
          ondblclick: () => outline.rename?.(n),
        },
        n.name || labelOf(n.kind),
        el('small', { textContent: labelOf(n.kind) }),
      );
      const div = el('div', {}, twist, name);
      div.style.paddingLeft = Math.min(depth, 9) * 14 + 'px';
      div.setAttribute('role', 'treeitem');
      div.setAttribute('aria-selected', String(store.S.includes(n)));
      div.setAttribute('aria-current', String(n === at));
      if (kids.length) div.setAttribute('aria-expanded', String(open));
      out.push(div);
      if (!open) return;
      kids.slice(0, MAX).forEach((k) => row(k, depth + 1));
      if (kids.length > MAX) out.push(el('p', { textContent: `${kids.length - MAX} more. Use Find to reach them.` }));
    };
    row(store.D.root, 0);
    const box = $('rows'),
      top = box.scrollTop;
    box.replaceChildren(...out);
    box.scrollTop = top;
    if (follow) box.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
    follow = false;
    listLinks();
  });
}

// ---------- links in the outline ----------
const WAYS: [Way, string, string][] = [
  ['in', 'Inbound', 'to'],
  ['out', 'Outbound', 'from'],
  ['both', 'Both ways', 'at'],
];
/** Such as "3 inbound, 2 outbound". */
export const countLinks = (links: Link[]) =>
  WAYS.map(([way, title]) => [links.filter((l) => l.way === way).length, title.toLowerCase()] as const)
    .filter(([n]) => n)
    .map(([n, title]) => `${n} ${title}`)
    .join(', ');
const called = (n: Box) => n.name || labelOf(n.kind);
/** Set after following a link, to bring its box into view in the outline. */
let follow = false;
function followLink({ other }: Link) {
  stop();
  const p = up(other)!;
  reveal(p);
  follow = true;
  select(other);
  // One column or method says little on its own, so stay with the table or class around it.
  void fly(isRow(other.kind) ? p : other);
}
/** What the selected box is joined to, below the outline. */
function listLinks() {
  const n = store.S.length === 1 ? store.S[0] : null,
    links = n ? linksOf(store.D, n) : [],
    box = $('links'),
    MAX = 200,
    focused = box.contains(document.activeElement);
  box.hidden = !n || !up(n);
  if (!n || box.hidden) return box.replaceChildren();
  const out: Node[] = [el('h2', { textContent: `Links of ${called(n)}` })];
  for (const [way, title, side] of WAYS) {
    const some = links.filter((l) => l.way === way);
    if (!some.length) continue;
    out.push(el('h3', { className: way, textContent: `${title} (${some.length})` }));
    for (const l of some.slice(0, MAX)) {
      const path = store.D.path(l.other).slice(1, -1).map(called),
        about = [
          l.e.label && `“${l.e.label}”`,
          path.length && `in ${path[path.length - 1]}`,
          l.own !== n && `${side} ${called(l.own)}`,
        ];
      out.push(
        el(
          'button',
          {
            type: 'button',
            title: [...path, called(l.other)].join(' / '),
            onclick: () => followLink(l),
          },
          called(l.other),
          el('small', { textContent: about.filter(Boolean).join(', ') }),
        ),
      );
    }
    if (some.length > MAX)
      out.push(el('p', { textContent: `${some.length - MAX} more ${plural('link', some.length - MAX)}.` }));
  }
  if (!links.length) out.push(el('p', { textContent: 'No lines go in or out.' }));
  box.replaceChildren(...out);
  box.scrollTop = 0;
  if (focused) (box.querySelector('button') ?? $('c')).focus();
}

// ---------- breadcrumbs and zoom level ----------
let where = '';
/** Another diagram is open, so start afresh. */
export function forgetPlaces() {
  where = '';
  expanded.clear();
}
export function crumbs() {
  const { D } = store,
    at = here(),
    p = D.path(at),
    key = p.map((q) => q.id + q.name).join('/');
  if (key !== where) {
    where = key;
    const list: (Box | null)[] = p.length > 9 ? [p[0], null, ...p.slice(-6)] : p;
    $('crumbs').replaceChildren(
      ...list.map((q) =>
        q
          ? el('button', {
              textContent: q.name || labelOf(q.kind),
              onclick: () => {
                stop();
                void fly(q);
              },
            })
          : el('button', { textContent: `… ${p.length - 7} levels`, disabled: true }),
      ),
    );
    $('crumbs').scrollLeft = 1e6;
    if (!$('tree').hidden) {
      reveal(at);
      listTree();
    }
  }
  let lg = Math.log10(view.cam.k);
  for (let q = view.cam.f; up(q); q = up(q)!) lg -= Math.log10(q.w / UNIT);
  lg -= Math.log10(frame(D.root).k);
  const z = 10 ** lg;
  $('zoom').textContent =
    lg < 1
      ? z.toFixed(1) + '×'
      : lg < 6
        ? Math.round(z).toLocaleString('en-US') + '×'
        : '10' + [...String(Math.floor(lg))].map((d) => '⁰¹²³⁴⁵⁶⁷⁸⁹'[+d]).join('') + '×';
}

// ---------- pop-ups ----------
/** The exported page has only some of these. */
const pops = () => ['menu', 'find', 'ctx'].map($).filter(Boolean);
export function toggle(id: 'menu' | 'find' | 'ctx', on = $(id).hidden) {
  for (const p of pops()) p.hidden = !(p.id === id && on);
  $('bmenu')?.setAttribute('aria-expanded', String(!$('menu').hidden));
}
export const popOpen = () => pops().some((p) => !p.hidden);

export function search() {
  const { D } = store,
    q = $<HTMLInputElement>('q').value.trim().toLowerCase(),
    hits: Box[] = [];
  if (!q) hits.push(...D.root.kids.slice(0, 30));
  else
    for (const n of D.byId.values()) {
      if (!up(n) || !`${n.name} ${labelOf(n.kind)}`.toLowerCase().includes(q)) continue;
      hits.push(n);
      if (hits.length > 500) break;
    }
  const first = (n: Box) => +n.name.toLowerCase().startsWith(q);
  if (q) hits.sort((a, b) => first(b) - first(a) || D.path(a).length - D.path(b).length);
  $('hits').replaceChildren(
    ...hits.slice(0, 30).map((n) =>
      el(
        'button',
        {
          type: 'button',
          onclick: () => {
            toggle('find', false);
            $('c').focus();
            stop();
            select(n);
            void fly(n);
          },
        },
        n.name || labelOf(n.kind),
        el('small', {
          textContent: `${labelOf(n.kind)} in ${D.path(n)
            .slice(0, -1)
            .map((p) => p.name)
            .join(' / ')}`,
        }),
      ),
    ),
  );
  if (!hits.length) $('hits').textContent = 'Nothing with that name.';
}
export function openFind() {
  stop();
  toggle('find');
  if ($('find').hidden) return;
  $<HTMLInputElement>('q').value = '';
  search();
  $('q').focus();
}

/** Visits a few levels, deepest first where the diagram is fullest. */
const TOUR = [
  'root',
  'orders',
  'checkout',
  'OrderService',
  'place',
  'st3',
  'root',
  'ordersdb',
  't_orders',
  'status',
  'root',
];
export async function tour() {
  stop();
  select([]);
  const id = (view.touring = Math.random()),
    { D } = store;
  let list = TOUR.map((s) => D.byId.get(s)).filter((n): n is Box => !!n);
  if (list.length < TOUR.length) {
    list = [D.root];
    for (
      let n: Box | undefined = D.root;
      (n = n.kids.filter((k) => !isLeaf(k.kind)).sort((a, c) => c.kids.length - a.kids.length)[0]);
    )
      list.push(n);
    list.push(D.root);
  }
  for (const n of list) {
    if (!(await fly(n)) || view.touring !== id) break;
    await new Promise((r) => setTimeout(r, 1100));
    if (view.touring !== id) break;
  }
  if (view.touring === id) view.touring = 0;
}
