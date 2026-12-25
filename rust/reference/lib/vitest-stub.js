// Runs the tests of test/sql.test.ts for the SQL that is in them. Nothing is checked here.
const any = new Proxy(function () {}, { get: () => any, apply: () => any });
export const expect = () => any;
export const test = (name, f) => {
  globalThis.__test = name;
  f();
};
