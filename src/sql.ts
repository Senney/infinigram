// Reads CREATE TABLE and ALTER TABLE statements into tables, columns and foreign keys.
// Written for the everyday parts of PostgreSQL, MySQL, SQLite and SQL Server. Anything it does not know is skipped.

export interface Column {
  name: string;
  type: string;
  pk: boolean;
  required: boolean;
  unique: boolean;
  /** Allowed values, from an enum or a CHECK ... IN (...). */
  values: string[];
}
export interface Table {
  name: string;
  columns: Column[];
}
export interface ForeignKey {
  from: string;
  column: string;
  to: string;
  target: string;
}
export interface Schema {
  tables: Table[];
  keys: ForeignKey[];
}

type Token = { s: string; kind: 'word' | 'name' | 'string' | 'mark' };

function tokens(sql: string): Token[] {
  const out: Token[] = [];
  const re =
    /--[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/|'((?:[^'\\]|''|\\.)*)'|"((?:[^"]|"")*)"|`([^`]*)`|\[([A-Za-z_][^\]]*)\]|\$(\w*)\$[\s\S]*?\$\5\$|([\p{L}_][\p{L}\p{N}_$]*|\d+(?:\.\d+)?)|(\S)/gu;
  for (const m of sql.matchAll(re)) {
    if (m[1] !== undefined) out.push({ s: m[1].replace(/''/g, "'"), kind: 'string' });
    else if (m[2] !== undefined || m[3] !== undefined || m[4] !== undefined)
      out.push({ s: m[2]?.replace(/""/g, '"') ?? m[3] ?? m[4], kind: 'name' });
    else if (m[6] !== undefined) out.push({ s: m[6], kind: 'word' });
    else if (m[7] !== undefined) out.push({ s: m[7], kind: 'mark' });
  }
  return out;
}

const is = (t: Token | undefined, ...words: string[]) => !!t && t.kind === 'word' && words.includes(t.s.toUpperCase());
const mark = (t: Token | undefined, s: string) => !!t && t.kind === 'mark' && t.s === s;

/** Splits at a mark, ignoring any inside brackets. */
function split(ts: Token[], at: string): Token[][] {
  const out: Token[][] = [[]];
  let depth = 0;
  for (const t of ts) {
    if (mark(t, '(')) depth++;
    else if (mark(t, ')')) depth--;
    if (depth <= 0 && mark(t, at)) out.push([]);
    else out[out.length - 1].push(t);
  }
  return out.filter((l) => l.length);
}

/** The tokens inside the brackets that open at or after i, and where they close. */
function brackets(ts: Token[], i: number): [Token[], number] {
  while (i < ts.length && !mark(ts[i], '(')) i++;
  let depth = 0;
  for (let j = i; j < ts.length; j++) {
    if (mark(ts[j], '(')) depth++;
    else if (mark(ts[j], ')') && --depth === 0) return [ts.slice(i + 1, j), j + 1];
  }
  return [ts.slice(i + 1), ts.length];
}

/** A name such as shop.orders. Returns the last part, which is the one people use. */
function readName(ts: Token[], i: number): [string, number] {
  let name = ts[i]?.s ?? '';
  i++;
  while (mark(ts[i], '.')) {
    name = ts[i + 1]?.s ?? name;
    i += 2;
  }
  return [name, i];
}

const names = (ts: Token[]) => split(ts, ',').map((l) => l[0].s);
const strings = (ts: Token[]) => ts.filter((t) => t.kind === 'string').map((t) => t.s);
const AFTER_TYPE = [
  'NOT',
  'NULL',
  'DEFAULT',
  'PRIMARY',
  'UNIQUE',
  'REFERENCES',
  'CHECK',
  'CONSTRAINT',
  'COLLATE',
  'GENERATED',
  'AUTO_INCREMENT',
  'AUTOINCREMENT',
  'IDENTITY',
  'COMMENT',
  'ON',
  'AS',
  'KEY',
  'CHARSET',
  'ENCODE',
  'STORED',
  'VIRTUAL',
  'INVISIBLE',
  'ROWGUIDCOL',
  'SPARSE',
];

export function parseSql(sql: string): Schema {
  const tables = new Map<string, Table>();
  const keys: ForeignKey[] = [];
  const enums = new Map<string, string[]>();
  const find = (name: string) => tables.get(name.toLowerCase());
  const column = (t: Table, name: string) => t.columns.find((c) => c.name.toLowerCase() === name.toLowerCase());

  const reference = (table: string, cols: string[], ts: Token[], i: number) => {
    const [to, next] = readName(ts, i + 1);
    const targets = mark(ts[next], '(') ? names(brackets(ts, next)[0]) : [];
    cols.forEach((c, k) => keys.push({ from: table, column: c, to, target: targets[k] ?? '' }));
  };

  /** PRIMARY KEY (...), FOREIGN KEY (...) and the like. Returns false if this is a column instead. */
  const constraint = (table: Table, ts: Token[]): boolean => {
    let i = 0;
    if (is(ts[0], 'CONSTRAINT')) i = is(ts[1], 'PRIMARY', 'FOREIGN', 'UNIQUE', 'CHECK') && !mark(ts[2], '.') ? 1 : 2;
    const t = ts[i];
    if (is(t, 'PRIMARY') && is(ts[i + 1], 'KEY')) {
      for (const c of names(brackets(ts, i)[0])) {
        const col = column(table, c);
        if (col) col.pk = col.required = true;
      }
      return true;
    }
    if (is(t, 'FOREIGN') && is(ts[i + 1], 'KEY')) {
      const [cols, next] = brackets(ts, i);
      const r = ts.findIndex((q, j) => j >= next && is(q, 'REFERENCES'));
      if (r > 0) reference(table.name, names(cols), ts, r);
      return true;
    }
    if (is(t, 'UNIQUE')) {
      const cols = names(brackets(ts, i)[0]);
      const col = cols.length === 1 && column(table, cols[0]);
      if (col) col.unique = true;
      return true;
    }
    if (is(t, 'CHECK')) {
      check(table, brackets(ts, i)[0]);
      return true;
    }
    if (
      is(t, 'EXCLUDE', 'LIKE', 'FULLTEXT', 'SPATIAL', 'PERIOD') &&
      i + 1 < ts.length &&
      !is(ts[1], 'TEXT', 'VARCHAR', 'INT')
    )
      return true;
    if (is(t, 'KEY', 'INDEX') && (mark(ts[1], '(') || mark(ts[2], '('))) {
      // KEY name (col) is an index. A column called "key" is followed by a type, whose brackets hold only a number.
      const inner = brackets(ts, 1)[0];
      return !/^\d+$/.test(inner[0]?.s ?? '');
    }
    return i > 0;
  };

  /** status IN ('a', 'b'), or PostgreSQL's own spelling: status = ANY (ARRAY['a', 'b']) */
  const check = (table: Table, ts: Token[]) => {
    const at = ts.findIndex((t) => is(t, 'IN', 'ANY'));
    if (at < 1) return;
    const col = ts
      .slice(0, at)
      .map((t) => column(table, t.s))
      .find(Boolean);
    const values = strings(brackets(ts, at)[0]);
    if (col && values.length) col.values = values;
  };

  const addColumn = (table: Table, ts: Token[]) => {
    const name = ts[0].s;
    let end = 1;
    while (end < ts.length && !(is(ts[end], ...AFTER_TYPE) && end > 1)) {
      if (mark(ts[end], '(')) end = brackets(ts, end)[1];
      else end++;
    }
    const typed = ts.slice(1, end);
    let type = '';
    for (const t of typed) {
      const word = t.kind === 'string' ? `'${t.s}'` : t.s;
      type += (type && !/^[(),.[\]]$/.test(word) && !/[(.,[]$/.test(type) ? ' ' : '') + word;
    }
    const col: Column = { name, type: type.toLowerCase(), pk: false, required: false, unique: false, values: [] };
    if (is(typed[0], 'ENUM', 'SET')) {
      col.values = strings(typed);
      col.type = typed[0].s.toLowerCase();
    }
    table.columns.push(col);
    for (let i = end; i < ts.length; i++) {
      if (is(ts[i], 'PRIMARY')) col.pk = col.required = true;
      else if (is(ts[i], 'UNIQUE')) col.unique = true;
      else if (is(ts[i], 'NOT') && is(ts[i + 1], 'NULL')) col.required = true;
      else if (is(ts[i], 'REFERENCES')) reference(table.name, [name], ts, i);
      else if (is(ts[i], 'CHECK')) check(table, brackets(ts, i)[0]);
      if (mark(ts[i], '(')) i = brackets(ts, i)[1] - 1;
    }
  };

  // SQL Server scripts separate statements with GO, or not at all, so also break before each CREATE and ALTER.
  const statements = split(tokens(sql), ';').flatMap((l) => {
    const cuts = [0];
    l.forEach((t, i) => {
      if (
        i &&
        ((is(t, 'CREATE') && is(l[i + 1], 'TABLE', 'TYPE', 'UNIQUE', 'INDEX', 'NONCLUSTERED')) ||
          (is(t, 'ALTER') && is(l[i + 1], 'TABLE')) ||
          is(t, 'GO'))
      )
        cuts.push(i);
    });
    return cuts.map((c, k) => l.slice(c, cuts[k + 1])).filter((q) => q.length);
  });
  for (const ts of statements) {
    let i = 0;
    if (is(ts[0], 'GO')) i++;
    if (is(ts[i], 'CREATE')) {
      i++;
      while (is(ts[i], 'TEMP', 'TEMPORARY', 'UNLOGGED', 'GLOBAL', 'LOCAL', 'EXTERNAL', 'FOREIGN')) i++;
      if (is(ts[i], 'TYPE')) {
        const [name, next] = readName(ts, i + 1);
        if (is(ts[next], 'AS') && is(ts[next + 1], 'ENUM')) enums.set(name.toLowerCase(), strings(ts.slice(next)));
      } else if (is(ts[i], 'TABLE')) {
        i++;
        if (is(ts[i], 'IF')) i += 3;
        const [name, next] = readName(ts, i);
        if (!mark(ts[next], '(')) continue; // CREATE TABLE ... AS SELECT, or a partition
        const table: Table = { name, columns: [] };
        tables.set(name.toLowerCase(), table);
        const later: Token[][] = [];
        for (const item of split(brackets(ts, next)[0], ',')) {
          if (is(item[0], 'CONSTRAINT', 'PRIMARY', 'FOREIGN', 'UNIQUE', 'CHECK')) later.push(item);
          else if (!constraint(table, item)) addColumn(table, item);
        }
        for (const item of later) constraint(table, item);
      }
    } else if (is(ts[i], 'ALTER') && is(ts[i + 1], 'TABLE')) {
      i += 2;
      while (is(ts[i], 'ONLY', 'IF', 'EXISTS')) i++;
      const [name, next] = readName(ts, i);
      const table = find(name);
      if (!table) continue;
      for (const part of split(ts.slice(next), ',')) {
        const add = part.findIndex((t) => is(t, 'ADD'));
        if (add < 0) continue;
        let rest = part.slice(add + 1);
        if (is(rest[0], 'CONSTRAINT', 'PRIMARY', 'FOREIGN', 'UNIQUE', 'CHECK')) constraint(table, rest);
        else {
          if (is(rest[0], 'COLUMN')) rest = rest.slice(1);
          if (is(rest[0], 'IF')) rest = rest.slice(3);
          if (rest.length > 1 && !constraint(table, rest)) addColumn(table, rest);
        }
      }
    }
  }
  for (const t of tables.values())
    for (const c of t.columns)
      if (!c.values.length) c.values = enums.get(c.type.replace(/^.*\./, '').replace(/"/g, '')) ?? [];
  // Keep keys whose table is here, and point those with no column at the primary key.
  const kept: ForeignKey[] = [];
  for (const k of keys) {
    const a = find(k.from),
      b = find(k.to);
    if (!a || !b) continue;
    const target = (k.target && column(b, k.target)) || b.columns.find((c) => c.pk);
    const col = column(a, k.column);
    if (col) kept.push({ from: a.name, column: col.name, to: b.name, target: target?.name ?? '' });
  }
  return { tables: [...tables.values()], keys: kept };
}
