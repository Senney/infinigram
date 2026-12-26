// The licences of the Rust libraries that are really in a program: what `cargo tree` lists for the system it is built
// for, without what only builds or tests it. A licence that is not on the list below stops the build.
// Usage: node rust/installer/licences.mjs <package> <target>...   (prints the notice)
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const rust = path.resolve(here, '..');

// Allowed in a closed, commercial product. The order is the preference where a library offers a choice.
export const ALLOWED = [
  'MIT',
  'MIT-0',
  'Apache-2.0',
  'BSD-2-Clause',
  'BSD-3-Clause',
  'ISC',
  'Zlib',
  'BSL-1.0',
  '0BSD',
  'Unlicense',
  'CC0-1.0',
  'Unicode-3.0',
  'Unicode-DFS-2016',
  'OFL-1.1',
];

/**
 * The licences under which a library with this SPDX expression is used: one side of an OR, both of an AND. Null when the
 * expression cannot be satisfied from the list, or cannot be read.
 */
export function choose(expression, allowed = ALLOWED) {
  // Cargo's old way of writing a choice is a slash.
  const tokens = String(expression ?? '')
    .replaceAll('/', ' OR ')
    .match(/\(|\)|[^\s()]+/g);
  if (!tokens) return null;
  let i = 0,
    broken = false;
  const rank = (ids) => Math.max(...ids.map((id) => allowed.indexOf(id)));
  const one = () => {
    const t = tokens[i++];
    if (t === '(') {
      const inner = either();
      if (tokens[i++] !== ')') broken = true;
      return inner;
    }
    if (!t || t === ')' || t === 'AND' || t === 'OR' || t === 'WITH') {
      broken = true;
      return null;
    }
    // An exception only adds permissions.
    if (tokens[i] === 'WITH') i += 2;
    return allowed.includes(t) ? [t] : null;
  };
  const all = () => {
    let ids = one();
    while (tokens[i] === 'AND') {
      i++;
      const more = one();
      ids = ids && more ? [...new Set([...ids, ...more])] : null;
    }
    return ids;
  };
  const either = () => {
    let ids = all();
    while (tokens[i] === 'OR') {
      i++;
      const other = all();
      if (other && (!ids || rank(other) < rank(ids))) ids = other;
    }
    return ids;
  };
  const ids = either();
  return broken || i !== tokens.length ? null : ids;
}

const cargo = (args) =>
  execFileSync('cargo', args, {
    cwd: rust,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
    maxBuffer: 1 << 28,
  });

/** The libraries from outside this repository that `pkg` holds when built for any of `targets`. */
export function libraries(pkg, targets) {
  const found = new Map();
  for (const target of targets) {
    const tree = cargo(
      ['tree', '-p', pkg, '--target', target, '-e', 'normal,no-proc-macro'].concat(['--prefix', 'none', '-f', '{p}']),
    );
    const used = new Set(
      tree
        .split('\n')
        .map((l) => /^(\S+) v(\S+)/.exec(l))
        .filter(Boolean)
        .map((m) => `${m[1]} ${m[2]}`),
    );
    const meta = JSON.parse(cargo(['metadata', '--format-version', '1', '--filter-platform', target]));
    for (const p of meta.packages) {
      const key = `${p.name} ${p.version}`;
      // Our own crates have no source.
      if (p.source && used.has(key)) found.set(key, p);
    }
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

/** Each library with the licences it is used under. Throws, naming them all, if any has none that is allowed. */
export function checked(list) {
  const out = list.map((p) => ({ ...p, used: choose(p.license) }));
  const bad = out.filter((p) => !p.used).map((p) => `${p.name} ${p.version}: ${p.license ?? 'no licence given'}`);
  if (bad.length) throw new Error(`Libraries with a licence that is not allowed:\n  ${bad.join('\n  ')}`);
  return out;
}

const NOTICE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;
const FILE_OF = {
  MIT: /mit/i,
  'Apache-2.0': /apache/i,
  'BSD-2-Clause': /bsd/i,
  'BSD-3-Clause': /bsd/i,
  Zlib: /zlib/i,
  'BSL-1.0': /bsl|boost/i,
  Unlicense: /unlicense/i,
};
const read = (f) => readFileSync(f, 'utf8').replace(/\r\n?/g, '\n').trim();

/** The licence files a library ships, as far as they concern the licences it is used under. */
function shipped(p) {
  const dir = path.dirname(p.manifest_path);
  const all = readdirSync(dir)
    .filter((f) => NOTICE.test(f) && !/\.(rs|py|sh)$/i.test(f))
    .flatMap((f) => {
      const at = path.join(dir, f);
      return statSync(at).isDirectory() ? readdirSync(at).map((g) => path.join(f, g)) : [f];
    });
  if (p.license_file && existsSync(path.join(dir, p.license_file)) && !all.includes(p.license_file))
    all.push(p.license_file);
  // Where there is one file per choice, only the chosen ones matter.
  const theirs = p.used.map((id) => all.filter((f) => FILE_OF[id]?.test(f)));
  const picked = theirs.every((f) => f.length)
    ? [...new Set([...theirs.flat(), ...all.filter((f) => /^(notice|copyright)/i.test(f))])]
    : all;
  return picked.sort().map((f) => read(path.join(dir, f)));
}

/** For a library that ships no licence file: the licence's own text, naming its authors. */
function standard(p) {
  return p.used.map((id) => {
    const file = path.join(here, 'licence-texts', `${id}.txt`);
    if (!existsSync(file)) throw new Error(`${p.name} ships no licence file, and there is no text here for ${id}.`);
    const who = `the ${p.name} authors${p.authors.length ? ` (${p.authors.join(', ')})` : ''}`;
    return read(file).replace('<year> <copyright holders>', who);
  });
}

const RULE = '-'.repeat(72);

/**
 * The notice that goes beside the program. `extra` is a list of [title, text] for what cargo does not know of.
 */
export function notices(pkg, targets, extra = []) {
  const list = checked(libraries(pkg, targets));
  const texts = new Map();
  for (const p of list) {
    const files = shipped(p);
    for (const text of files.length ? files : standard(p)) {
      // The same words laid out differently are the same licence.
      const key = text.replace(/\s+/g, ' ');
      const held = texts.get(key) ?? { text, by: [] };
      held.by.push(`${p.name} ${p.version}`);
      texts.set(key, held);
    }
  }
  const mit = read(path.join(here, 'licence-texts', 'MIT.txt'));
  const own = [
    [
      'The Rust standard library, used under the MIT License',
      mit.replace('<year> <copyright holders>', 'The Rust Project Contributors'),
    ],
    ...extra,
  ];
  return [
    `Third-party software in this program

It is built from the Rust libraries listed here, each used under the licence named after it. Their notices follow the
list. The licences of the icons and fonts are in LICENSES.txt.

${list.map((p) => `${p.name} ${p.version}: ${p.used.join(' and ')}${p.repository ? `, ${p.repository}` : ''}`).join('\n')}`,
    ...[...texts.values()].map((t) => `Used by: ${t.by.join(', ')}\n\n${t.text}`),
    ...own.map(([title, text]) => `${title}\n\n${text}`),
  ]
    .join(`\n\n${RULE}\n\n`)
    .concat('\n');
}

/**
 * The short notice that every exported page carries for its WebAssembly: who holds the rights, and each licence once.
 */
export function shortNotice(pkg, target) {
  const list = checked(libraries(pkg, [target]));
  const mit = list.filter((p) => p.used.includes('MIT'));
  const rights = new Set();
  for (const p of mit)
    for (const text of shipped(p))
      // Only the lines that name a holder, not the words "copyright notice" of the licence itself.
      for (const line of text.split('\n'))
        if (/^\s*(Copyright|©)\s.*(\(c\)|©|\d{4})/i.test(line) && !/yyyy|<year>/i.test(line)) {
          // Some leave out the holder, which says nothing.
          if (/[a-z]{2}/i.test(line.replace(/copyright|\(c\)/gi, ''))) rights.add(line.trim());
        }
  const words = read(path.join(here, 'licence-texts', 'MIT.txt'));
  const permission = words.slice(words.indexOf('Permission is hereby granted'));
  const out = [
    `WebAssembly: built from the Rust standard library and these libraries, used under the MIT License unless another is
named: ${list.map((p) => (p.used.join() === 'MIT' ? p.name : `${p.name} (${p.used.join(' and ')})`)).join(', ')}.
${[...rights].join('\n')}
Copyright (c) The Rust Project Contributors, and the authors of each library

${permission}`,
  ];
  const unicode = list.filter((p) => p.used.includes('Unicode-3.0'));
  if (unicode.length) {
    const text = shipped(unicode[0]).find((t) => /UNICODE LICENSE/i.test(t));
    if (!text) throw new Error(`No Unicode licence text in ${unicode[0].name}.`);
    out.push(`Unicode data in ${unicode.map((p) => p.name).join(', ')}:\n\n${text}`);
  }
  return out.join('\n\n');
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const [pkg, ...targets] = process.argv.slice(2);
  process.stdout.write(notices(pkg, targets));
}
