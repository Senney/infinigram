import { parseSql as real } from '../../../src/sql';

export const seen: [string, string][] = [];
export function parseSql(sql: string) {
  if (!seen.some((s) => s[1] === sql)) seen.push([(globalThis as { __test?: string }).__test ?? '', sql]);
  return real(sql);
}
