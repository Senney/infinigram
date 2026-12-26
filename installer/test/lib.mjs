// What the tests of the installers share.
import assert from 'node:assert';
import fs from 'node:fs';

export const ok = (t) => console.log('ok   ' + t);
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export async function until(what, f, seconds = 90) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await wait(250)) if (await f()) return;
  throw new Error('Waited too long for: ' + what);
}

/** Talks to an `infinigram mcp` that was started with its input and output as pipes, as an AI app does. */
export async function mcpClient(child) {
  const waiting = new Map();
  let got = '',
    id = 0;
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (part) => {
    got += part;
    for (let at; (at = got.indexOf('\n')) >= 0; got = got.slice(at + 1)) {
      const m = JSON.parse(got.slice(0, at));
      waiting.get(m.id)?.(m.result ?? m.error);
    }
  });
  const ask = (method, params) =>
    new Promise((resolve, reject) => {
      const n = ++id;
      const late = setTimeout(() => reject(new Error(`No answer to ${method}`)), 60000);
      waiting.set(n, (v) => (clearTimeout(late), resolve(v)));
      child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: n, method, params }) + '\n');
    });
  await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 't', version: '1' } });
  child.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
  child.outline = async () => {
    const r = await ask('tools/call', { name: 'outline', arguments: {} });
    return { text: r.content?.[0]?.text ?? '', error: !!r.isError };
  };
  child.alive = () => child.exitCode === null && child.signalCode === null;
  return child;
}

/** Waits for the app behind the line, and returns what it says of its diagram. */
export async function reached(server) {
  let answer;
  await until('the app to answer over MCP', async () => !(answer = await server.outline()).error, 120);
  return answer.text;
}

/** Waits for the screenshot that the app was asked for, and checks that something was drawn. */
export async function pictured(file) {
  await until('the screenshot', () => fs.existsSync(file) && fs.statSync(file).size > 0, 90);
  await wait(500);
  const png = fs.readFileSync(file);
  assert.equal(png.toString('latin1', 1, 4), 'PNG');
  assert(png.length > 15000, `The window looks empty (${png.length} bytes)`);
}
