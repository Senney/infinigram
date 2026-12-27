// The thin part of the page inside an exported HTML file. It starts the WebAssembly, plays its drawing back on the
// canvas, passes input on and fills the panels. What is in the diagram and where it is on screen is all in Rust.
(async () => {
  const $ = (id) => document.getElementById(id);
  const el = (tag, props = {}, ...kids) => {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...kids);
    return e;
  };
  /** Small settings kept on this device. Storage can be switched off, so nothing may depend on it. */
  const prefs = {
    get: (k) => {
      try {
        return localStorage.getItem(k);
      } catch {
        return null;
      }
    },
    set: (k, v) => {
      try {
        localStorage.setItem(k, v);
      } catch {}
    },
  };
  const canvas = $('c'),
    g = canvas.getContext('2d'),
    ruler = document.createElement('canvas').getContext('2d');
  const SANS = '"Schibsted Grotesk",system-ui,sans-serif',
    MONO = '"JetBrains Mono",ui-monospace,monospace';
  const WEIGHT = [400, 500, 700, 400, 600],
    FAMILY = [SANS, SANS, SANS, MONO, MONO];

  // ---------- what the file holds ----------
  /** The bytes of a data block: base64 of gzip. */
  const unpack = async (id) => {
    const text = atob($(id).textContent),
      bytes = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
    const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  };

  // ---------- WebAssembly ----------
  let wasm, memory;
  const decoder = new TextDecoder(),
    encoder = new TextEncoder();
  const text = (at, len) => decoder.decode(new Uint8Array(memory.buffer, at, len));
  const pictures = new Map();
  const env = {
    measure(at, len, face) {
      ruler.font = `${WEIGHT[face]} 100px ${FAMILY[face]}`;
      return ruler.measureText(text(at, len)).width;
    },
    picture(id, idLen, src, srcLen) {
      const i = new Image();
      i.onload = () => draw();
      i.src = text(src, srcLen);
      pictures.set(text(id, idLen), i);
    },
    picture_width(id, len) {
      const i = pictures.get(text(id, len));
      return i?.complete ? i.naturalWidth : 0;
    },
    picture_height: (id, len) => pictures.get(text(id, len))?.naturalHeight ?? 0,
  };
  /** Copies bytes or a string into the module, as the address and length that a call takes. */
  const give = (what) => {
    const bytes = typeof what === 'string' ? encoder.encode(what) : what,
      at = wasm.alloc(bytes.length);
    new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
    return [at, bytes.length];
  };

  const [module, list, diagram] = await Promise.all([unpack('wasm'), unpack('icons'), unpack('diagram')]);
  wasm = (await WebAssembly.instantiate(module, { env })).instance.exports;
  memory = wasm.memory;

  const measureWindow = () => {
    const r = canvas.getBoundingClientRect();
    return [r.width || 800, r.height || 600];
  };
  const page = wasm.open(
    ...give(diagram),
    ...give(list),
    ...give($('diagram').dataset.start ?? ''),
    ...measureWindow(),
  );
  /** A question whose answer is JSON. */
  const ask = (name, ...args) => {
    const at = wasm[name](page, ...args);
    return JSON.parse(text(at, wasm.out_len(page)));
  };

  // ---------- drawing ----------
  const strings = [],
    paths = [],
    colors = new Map();
  const color = (v) => {
    let c = colors.get(v);
    if (!c) colors.set(v, (c = '#' + v.toString(16).padStart(6, '0')));
    return c;
  };
  /** Plays back the calls of a frame. The numbers are the same as in canvas_surface.rs. */
  function play(at, length) {
    const f = new Float64Array(memory.buffer, at, length);
    let i = 0,
      face = -1,
      px = -1,
      on = -1,
      off = -1;
    const dash = (a, b) => {
      if (a === on && b === off) return;
      on = a;
      off = b;
      g.setLineDash(a || b ? [a, b] : []);
    };
    const font = (a, b) => {
      if (a === face && b === px) return;
      face = a;
      px = b;
      g.font = `${WEIGHT[a]} ${b.toFixed(1)}px ${FAMILY[a]}`;
      g.letterSpacing = a > 2 ? '0.01px' : '0px'; // the tiny spacing turns off joined-up code symbols
    };
    dash(0, 0);
    g.textBaseline = 'middle';
    while (i < length) {
      switch (f[i++]) {
        case 0:
          g.beginPath();
          break;
        case 1:
          g.moveTo(f[i++], f[i++]);
          break;
        case 2:
          g.lineTo(f[i++], f[i++]);
          break;
        case 3:
          g.quadraticCurveTo(f[i++], f[i++], f[i++], f[i++]);
          break;
        case 4:
          g.ellipse(f[i++], f[i++], f[i++], f[i++], 0, f[i++], f[i++]);
          break;
        case 5:
          g.arcTo(f[i++], f[i++], f[i++], f[i++], f[i++]);
          break;
        case 6:
          g.closePath();
          break;
        case 7:
          g.roundRect(f[i++], f[i++], f[i++], f[i++], f[i++]);
          break;
        case 8:
          g.ellipse(f[i++], f[i++], f[i++], f[i++], 0, 0, 2 * Math.PI);
          break;
        case 9:
          g.fillStyle = color(f[i++]);
          g.globalAlpha = f[i++];
          g.fill();
          break;
        case 10: {
          g.strokeStyle = color(f[i++]);
          g.globalAlpha = f[i++];
          g.lineWidth = f[i++];
          const round = f[i++];
          g.lineCap = round ? 'round' : 'butt';
          g.lineJoin = round ? 'round' : 'miter';
          dash(f[i++], f[i++]);
          g.stroke();
          break;
        }
        case 11: {
          const x = f[i++],
            y = f[i++],
            w = f[i++],
            h = f[i++];
          g.fillStyle = color(f[i++]);
          g.globalAlpha = f[i++];
          g.fillRect(x, y, w, h);
          break;
        }
        case 12: {
          const s = strings[f[i++]];
          font(f[i++], f[i++]);
          const x = f[i++],
            y = f[i++],
            align = f[i++],
            up = f[i++];
          g.fillStyle = color(f[i++]);
          g.globalAlpha = f[i++];
          g.textAlign = align === 0 ? 'left' : align === 1 ? 'center' : 'right';
          if (up) {
            g.save();
            g.translate(x, y);
            g.rotate(-Math.PI / 2);
            g.textAlign = 'center';
            g.fillText(s, 0, 0);
            g.restore();
          } else g.fillText(s, x, y);
          break;
        }
        case 13: {
          const s = f[i++],
            x = f[i++],
            y = f[i++],
            size = f[i++];
          const path = (paths[s] ??= new Path2D(strings[s]));
          g.save();
          g.translate(x, y);
          g.scale(size / 24, size / 24);
          g.strokeStyle = color(f[i++]);
          g.globalAlpha = f[i++];
          g.lineWidth = 1.75;
          g.lineCap = g.lineJoin = 'round';
          g.setLineDash([]);
          g.stroke(path);
          g.restore();
          break;
        }
        case 14: {
          const picture = pictures.get(strings[f[i++]]),
            x = f[i++],
            y = f[i++],
            w = f[i++],
            h = f[i++];
          g.globalAlpha = f[i++];
          g.drawImage(picture, x, y, w, h);
          break;
        }
        case 15:
          g.save();
          g.beginPath();
          g.rect(f[i++], f[i++], f[i++], f[i++]);
          g.clip();
          break;
        case 16:
          g.restore();
          face = on = -1; // restore took back the font and the dashes too
          break;
        case 17:
          strings[f[i++]] = text(f[i++], f[i++]);
          break;
        case 18:
          strings.length = paths.length = 0;
          break;
        default:
          return;
      }
    }
  }
  const density = () => Math.min(devicePixelRatio || 1, 2);
  function render() {
    const scale = density();
    g.setTransform(scale, 0, 0, scale, 0, 0);
    const at = wasm.paint(page);
    play(at, wasm.out_len(page));
    crumbs();
  }
  let queued = 0;
  const draw = () => {
    queued ||= requestAnimationFrame(() => {
      queued = 0;
      render();
    });
  };

  // ---------- flying ----------
  const calm = matchMedia('(prefers-reduced-motion:reduce)');
  let flight = null,
    touring = 0,
    tours = 0;
  const land = () => {
    if (!flight) return;
    cancelAnimationFrame(flight.raf);
    flight.done(false);
    flight = null;
  };
  const stop = () => {
    land();
    touring = 0;
  };
  function fly(n) {
    land();
    return new Promise((done) => {
      if (wasm.fly(page, n, calm.matches)) {
        draw();
        return done(true);
      }
      const tick = (t) => {
        const there = wasm.tick(page, t);
        draw();
        if (!there) flight.raf = requestAnimationFrame(tick);
        else {
          flight = null;
          done(true);
        }
      };
      flight = { done, raf: requestAnimationFrame(tick) };
    });
  }
  const flyTo = (n) => {
    stop();
    void fly(n);
  };
  const zoomAt = (x, y, z) => {
    stop();
    wasm.zoom_at(page, x, y, z);
    draw();
  };
  const zoomBy = (z) => zoomAt(wasm.width(page) / 2, wasm.height(page) / 2, z);
  const pan = (x, y) => {
    wasm.pan(page, x, y);
    draw();
  };

  // ---------- selection ----------
  /** What is selected, in full: text on the canvas can be cut short, and cannot be copied. */
  function details() {
    const d = ask('details');
    $('panel').hidden = !d;
    if (d) {
      $('kind').textContent = d.kind;
      $('name').textContent = d.name;
      $('desc').textContent = d.desc;
      $('code').textContent = d.code;
    }
    $('blinks').hidden = !d?.links;
    $('blinks').textContent = d?.links ?? '';
    $('fly').hidden = !d?.fly;
  }
  const changed = () => {
    details();
    listTree();
    draw();
  };
  const select = (n) => {
    wasm.select(page, n);
    changed();
  };

  // ---------- outline and links ----------
  let treeQueued = 0,
    /** Set after following a link, to bring its box into view in the outline. */
    follow = false;
  function listTree() {
    if ($('tree').hidden || treeQueued) return;
    treeQueued = requestAnimationFrame(() => {
      treeQueued = 0;
      const out = ask('tree').map((r) => {
        if (r.more) return el('p', { textContent: `${r.more} more. Use Find to reach them.` });
        const twist = el('button', {
          className: 'twist',
          textContent: r.kids ? (r.open ? '▾' : '▸') : '',
          tabIndex: -1,
          onclick: () => {
            wasm.twist(page, r.n);
            listTree();
          },
        });
        if (r.kids) twist.setAttribute('aria-label', (r.open ? 'Close ' : 'Open ') + r.name);
        const name = el(
          'button',
          {
            className: 'name',
            title: r.name,
            onclick: () => {
              stop();
              select(r.n);
              void fly(r.n);
            },
          },
          r.name || r.kind,
          el('small', { textContent: r.kind }),
        );
        const div = el('div', {}, twist, name);
        div.style.paddingLeft = Math.min(r.depth, 9) * 14 + 'px';
        div.setAttribute('role', 'treeitem');
        div.setAttribute('aria-selected', String(r.sel));
        div.setAttribute('aria-current', String(r.cur));
        if (r.kids) div.setAttribute('aria-expanded', String(r.open));
        return div;
      });
      const box = $('rows'),
        top = box.scrollTop;
      box.replaceChildren(...out);
      box.scrollTop = top;
      if (follow) box.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
      follow = false;
      listLinks();
    });
  }
  /** What the selected box is joined to, below the outline. */
  function listLinks() {
    const links = ask('links'),
      box = $('links'),
      focused = box.contains(document.activeElement);
    box.hidden = !links;
    if (!links) return box.replaceChildren();
    const out = [el('h2', { textContent: links.title })];
    for (const { way, title, rows, more } of links.groups) {
      out.push(el('h3', { className: way, textContent: title }));
      for (const r of rows)
        out.push(
          el(
            'button',
            {
              type: 'button',
              title: r.title,
              onclick: () => {
                stop();
                follow = true;
                const to = wasm.follow(page, r.n);
                changed();
                void fly(to);
              },
            },
            r.name,
            el('small', { textContent: r.about }),
          ),
        );
      if (more) out.push(el('p', { textContent: more }));
    }
    if (!links.groups.length) out.push(el('p', { textContent: 'No lines go in or out.' }));
    box.replaceChildren(...out);
    box.scrollTop = 0;
    if (focused) (box.querySelector('button') ?? canvas).focus();
  }

  // ---------- breadcrumbs and zoom level ----------
  function crumbs() {
    const list = ask('crumbs');
    if (list) {
      $('crumbs').replaceChildren(
        ...list.map((q) =>
          q.n
            ? el('button', { textContent: q.name, onclick: () => flyTo(q.n) })
            : el('button', { textContent: q.name, disabled: true }),
        ),
      );
      $('crumbs').scrollLeft = 1e6;
      if (!$('tree').hidden) {
        wasm.reveal_here(page);
        listTree();
      }
    }
    const lg = wasm.zoom_lg(page),
      z = 10 ** lg;
    const now =
      lg < 1
        ? z.toFixed(1) + '×'
        : lg < 6
          ? Math.round(z).toLocaleString('en-US') + '×'
          : '10' + [...String(Math.floor(lg))].map((d) => '⁰¹²³⁴⁵⁶⁷⁸⁹'[+d]).join('') + '×';
    if ($('zoom').textContent !== now) $('zoom').textContent = now;
  }

  // ---------- find and tour ----------
  const popOpen = () => !$('find').hidden;
  const toggle = (on = !popOpen()) => void ($('find').hidden = !on);
  function search() {
    const hits = ask('search', ...give($('q').value));
    $('hits').replaceChildren(
      ...hits.map((h) =>
        el(
          'button',
          {
            type: 'button',
            onclick: () => {
              toggle(false);
              canvas.focus();
              stop();
              select(h.n);
              void fly(h.n);
            },
          },
          h.name,
          el('small', { textContent: h.about }),
        ),
      ),
    );
    if (!hits.length) $('hits').textContent = 'Nothing with that name.';
  }
  function openFind() {
    stop();
    toggle();
    if (!popOpen()) return;
    $('q').value = '';
    search();
    $('q').focus();
  }
  /** Visits a few levels, deepest first where the diagram is fullest. */
  async function tour() {
    stop();
    select(0);
    const id = (touring = ++tours);
    for (const n of ask('tour')) {
      if (!(await fly(n)) || touring !== id) break;
      await new Promise((r) => setTimeout(r, 1100));
      if (touring !== id) break;
    }
    if (touring === id) touring = 0;
  }

  function showTree(on) {
    $('tree').hidden = !on;
    $('btree').setAttribute('aria-expanded', String(on));
    wasm.show_tree(page, on);
    if (on) listTree();
    draw();
  }

  // ---------- mouse, pen and touch ----------
  const touches = new Map();
  let press = null,
    tap = null;
  /** The middle of the fingers, and how far apart they are. */
  const grip = () => {
    const [a, b = a] = [...touches.values()];
    return { x: (a[0] + b[0]) / 2, y: (a[1] + b[1]) / 2, d: Math.hypot(a[0] - b[0], a[1] - b[1]) };
  };
  function clicked(x, y) {
    const now = performance.now(),
      again = tap && now - tap.t < 380 && Math.hypot(x - tap.x, y - tap.y) < 24;
    tap = again ? null : { t: now, x, y };
    const into = wasm.click(page, x, y, again ? 1 : 0);
    changed();
    if (into) flyTo(into);
  }
  canvas.addEventListener('pointerdown', (e) => {
    if (e.button > 1) return;
    if (e.button === 1) e.preventDefault();
    stop();
    toggle(false);
    canvas.focus({ preventScroll: true });
    canvas.setPointerCapture(e.pointerId);
    touches.set(e.pointerId, [e.clientX, e.clientY]);
    // A second finger makes it a pinch, never a click.
    press = { x: e.clientX, y: e.clientY, moved: touches.size > 1 || e.button === 1 };
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!press || !touches.has(e.pointerId)) return;
    if (!press.moved && Math.hypot(e.clientX - press.x, e.clientY - press.y) < 4) return;
    press.moved = true;
    const was = grip();
    touches.set(e.pointerId, [e.clientX, e.clientY]);
    const now = grip();
    pan(now.x - was.x, now.y - was.y);
    if (was.d > 0 && now.d > 0) zoomAt(now.x, now.y, now.d / was.d);
    canvas.style.cursor = 'grabbing';
  });
  for (const type of ['pointerup', 'pointercancel'])
    canvas.addEventListener(type, (e) => {
      if (!touches.delete(e.pointerId) || touches.size) return;
      canvas.style.cursor = '';
      if (type === 'pointerup' && press && !press.moved) clicked(e.clientX, e.clientY);
      press = null;
    });
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      stop();
      const keys = (e.ctrlKey ? 1 : 0) | (e.metaKey ? 2 : 0) | (e.shiftKey ? 4 : 0);
      wasm.wheel(page, e.deltaMode, e.deltaX, e.deltaY, keys, e.clientX, e.clientY);
      draw();
    },
    { passive: false },
  );

  // ---------- keyboard ----------
  addEventListener('keydown', (e) => {
    const k = e.key.toLowerCase(),
      typing = e.target instanceof HTMLInputElement,
      has = wasm.selection(page);
    if ((e.ctrlKey || e.metaKey) && k === 'k') {
      e.preventDefault();
      return openFind();
    }
    if (k === 'escape') {
      if (popOpen()) {
        toggle(false);
        canvas.focus();
      } else if (has) select(0);
      else flyTo(wasm.up(page, wasm.here(page)) || wasm.root(page));
      return;
    }
    // Leave typing, buttons and the browser's own shortcuts alone.
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.target instanceof HTMLButtonElement && (k === 'enter' || k === ' ')) return;
    const step = { arrowleft: [70, 0], arrowright: [-70, 0], arrowup: [0, 70], arrowdown: [0, -70] };
    if (k === '/') {
      e.preventDefault();
      openFind();
    } else if (k === 'enter' && has & 2) {
      const n = wasm.selected(page);
      select(0);
      flyTo(n);
    } else if (k === '+' || k === '=') zoomBy(1.3);
    else if (k === '-') zoomBy(1 / 1.3);
    else if (k === '0') flyTo(wasm.root(page));
    else if (step[k] && e.target !== $('code')) {
      e.preventDefault();
      stop();
      pan(...step[k]);
    }
  });

  // ---------- buttons ----------
  $('btree').onclick = () => showTree(!!$('tree').hidden);
  // On a small screen the outline covers the diagram, so it makes way once something is picked.
  $('rows').addEventListener('click', (e) => {
    if (wasm.width(page) <= 900 && e.target.closest('.name')) showTree(false);
  });
  $('links').addEventListener('click', (e) => {
    if (wasm.width(page) <= 900 && e.target.closest('button')) showTree(false);
  });
  $('blinks').onclick = () => showTree(true);
  $('bfind').onclick = openFind;
  $('btour').onclick = () => void tour();
  $('q').oninput = search;
  $('find').onsubmit = (e) => {
    e.preventDefault();
    $('hits').querySelector('button')?.click();
  };
  $('fly').onclick = () => {
    const n = wasm.selected(page);
    select(0);
    flyTo(n);
  };
  $('zi').onclick = () => zoomBy(1.6);
  $('zo').onclick = () => zoomBy(1 / 1.6);
  $('home').onclick = () => flyTo(wasm.root(page));

  // ---------- light and dark ----------
  function readTheme() {
    const probe = document.body.appendChild(el('i'));
    probe.style.color = 'light-dark(rgb(0, 0, 0), rgb(1, 1, 1))';
    wasm.set_dark(page, getComputedStyle(probe).color === 'rgb(1, 1, 1)');
    probe.remove();
  }
  function setTheme(t) {
    document.documentElement.dataset.theme = t;
    prefs.set('zoom-theme', t);
  }
  $('theme').onclick = () =>
    setTheme(getComputedStyle(document.body).backgroundColor === 'rgb(23, 21, 19)' ? 'light' : 'dark');

  // ---------- start ----------
  const saved = prefs.get('zoom-theme');
  if (saved) setTheme(saved);
  readTheme();
  // Text is measured once, so the fonts, which are in the file, come first.
  const fonts = () =>
    ['400 16px "Schibsted Grotesk"', '500 16px "Schibsted Grotesk"', '700 16px "Schibsted Grotesk"', '400 16px "JetBrains Mono"', '600 16px "JetBrains Mono"'].map((f) => document.fonts.load(f));
  await Promise.allSettled(fonts());
  function size() {
    const [w, h] = measureWindow();
    wasm.resize(page, w, h);
    canvas.width = w * density();
    canvas.height = h * density();
    render();
  }
  size();
  new ResizeObserver(size).observe(canvas);
  const themed = () => {
    readTheme();
    draw();
  };
  new MutationObserver(themed).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
  matchMedia('(prefers-color-scheme:dark)').addEventListener('change', themed);
  // A font that was not ready after all, or one of the system's for another script.
  document.fonts.addEventListener('loadingdone', () => {
    wasm.fonts_changed(page);
    draw();
  });
  // For the tests and the console.
  Object.assign(window, {
    __zoom: {
      id: (i) => wasm.find(page, ...give(i)),
      rect: (n) => ask('rect', n),
      state: () => ask('state'),
      fly,
      render,
    },
  });
  document.documentElement.dataset.ready = '1';
})();
