import { readFileSync } from 'node:fs';
import '../lib/stubs';
import { parseSql } from '../../../src/sql';
import '../../../test/sql.test';
import { write } from '../lib/common';
import { SCHEMAS } from '../lib/schemas';
import { sqlBoxes } from '../lib/sql-diagram';
import { seen } from '../lib/sql-spy';

const all: [string, string][] = [
  ...seen.map(([test, sql], i): [string, string] => [`test-${i}-${test.split(/[:,]/)[0]}`, sql]),
  ['test-shop-sql', readFileSync('test/shop.sql', 'utf8').replace(/\r\n/g, '\n')],
  ...SCHEMAS,
];
const cases = all.map(([name, sql]) => {
  const schema = parseSql(sql);
  try {
    return {
      name,
      sql,
      schema,
      ...sqlBoxes(sql, name.startsWith('pg') ? name : undefined),
      given: name.startsWith('pg') ? name : null,
    };
  } catch (err) {
    return { name, sql, schema, error: (err as Error).message };
  }
});
write('sql.json', {}, cases);
