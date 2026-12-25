// Holds the Rust MCP server against today's server.cjs: the same input goes to both, each with a pretend app behind
// the line, and whatever comes out has to be the same. With "app", it also runs test/mcp.mjs, the real Electron app and
// all, with the Rust server in the place of server.cjs.
// Usage, from the root of the repository, after `npm run build` and `cargo build -p infinigram-desk --example mcp`:
//   node rust/crates/desk/tests/mcp.mjs [app]
import assert from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client } from '@modelcontextprotocol/client';
import { StdioClientTransport } from '@modelcontextprotocol/client/stdio';

const root = path.resolve(fileURLToPath(new URL('../../../..', import.meta.url)));
const rust = process.env.SERVER || path.join(root, 'rust', 'target', 'debug', 'examples', 'mcp');
const today = [process.execPath, path.join(root, 'dist-electron', 'server.cjs')];
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'zmcp-'));
const picture = fs.readFileSync(path.join(root, 'build', 'icon.png')).toString('base64');
const answers = {
  outline: { text: 'Online shop #root\n  Orders service #orders\nArrows:\n  e1: … 😀 "quoted" \\ back' },
  find: { text: '1 box: Payments service / Refunds #refunds' },
  read: { text: 'There is no box called "Nowhere".', error: true },
  picture: { text: 'Orders service.', image: picture },
  show: { text: 'The app now shows Payments service #pay.' },
  suggest_changes: { text: 'Suggestion 1 is now shown in the app.' },
  suggestion_status: { text: 'Suggestion 1 was accepted. The diagram now has those changes.' },
  export_html: { text: 'This version of the app does not know that request. Update the app or the MCP server.', error: true },
};

/** A settings folder with a pretend app listening, and what it was asked. */
async function pretend(name) {
  const home = path.join(dir, name),
    own = path.join(home, 'Infinigram'),
    asked = [];
  fs.mkdirSync(own, { recursive: true });
  // Where a build to try out looks.
  fs.symlinkSync(own, path.join(home, 'Infinigram Rust preview'));
  const address = path.join(own, 'link.sock');
  const server = net.createServer((c) => {
    let got = '';
    c.setEncoding('utf8');
    c.on('data', (part) => {
      got += part;
      if (!got.includes('\n')) return;
      const { token, ...rest } = JSON.parse(got);
      assert.equal(token, 'secret');
      // The order of keys counts: the app lists what a `set` changes in the order it was sent.
      asked.push(JSON.stringify(rest));
      c.end(JSON.stringify(answers[rest.tool]) + '\n');
    });
  });
  await new Promise((done) => server.listen(address, done));
  const note = path.join(own, 'link.json');
  const open = () => fs.writeFileSync(note, JSON.stringify({ address, token: 'secret' }));
  open();
  return { asked, env: { ...process.env, XDG_CONFIG_HOME: home }, open, shut: () => fs.rmSync(note), server };
}

const changes = [
  { color: 'red', icon: 'x', code: 'c', description: 'd', type: 'Table', name: 'n', box: '#a', do: 'set', extra: 1 },
  { near: 'n', color: 'none', icon: 'i', code: 'c', description: 'd', type: 'T', key: 'k', name: 'n', in: 'p', do: 'add' },
  { near: 'a', in: 'b', box: 'c', do: 'move' },
  { path: [{ y: 1.5, x: 2, q: 3 }, { side: 'left', beside: 'a' }, { beside: 'b', x: 1, y: 2 }], head: 'arrow', tail: 'none', dashed: true, label: 'l', to: 'b', from: 'a', do: 'connect' },
  { path: [], head: 'many', arrow: 'e1', do: 'set_arrow' },
  { arrow: 'e2', do: 'delete' },
  { in: 'x', do: 'tidy' },
];
const calls = [
  ['outline', {}], ['outline', { box: '#orders', depth: 3 }], ['outline', { depth: 2.0 }], ['find', { text: 'refund', type: 'Service' }],
  ['read', { box: 'Nowhere' }], ['picture', {}], ['picture', undefined], ['show', { box: '#pay' }],
  ['suggest_changes', { replace: false, changes, summary: 'All kinds of change.' }],
  ['suggestion_status', { wait_seconds: 0.5 }], ['export_html', { path: '/tmp/a.html', replace: true }],
  // What breaks the limits is refused by the server itself.
  ['outline', { depth: 0 }], ['outline', { depth: 7, box: 5 }], ['outline', { depth: 1.5 }], ['outline', { depth: '2' }],
  ['outline', { box: null }], ['outline', { box: 'x'.repeat(2001) }], ['outline', { box: '😀'.repeat(1001) }],
  ['find', {}], ['find', { text: 1, type: 'y'.repeat(61) }], ['read', {}],
  ['suggestion_status', { wait_seconds: 51 }], ['suggestion_status', { wait_seconds: -1 }],
  ['suggest_changes', {}], ['suggest_changes', { summary: 's'.repeat(601), changes: 'no' }],
  ['suggest_changes', { summary: '', changes: [] }], ['suggest_changes', { summary: '', changes: Array(501).fill({ do: 'tidy', in: 'a' }) }],
  ['suggest_changes', { summary: '', changes: [1, null, 'a', [], {}, { do: 5 }, { do: 'fly' }] }],
  ['suggest_changes', { summary: '', changes: [{ do: 'add', name: '', color: 'pink', key: 5, type: null }] }],
  ['suggest_changes', { summary: '', changes: [{ do: 'connect', from: 'a', to: 'b', head: 'x', dashed: 'yes', path: [{ x: 1 }, { beside: 'a', side: 'under' }, 5, {}] }] }],
  ['suggest_changes', { summary: '', changes: [{ do: 'set_arrow', arrow: 'a'.repeat(101), path: Array(41).fill({ x: 1, y: 1 }) }] }],
  ['suggest_changes', { summary: '', changes: [{ do: 'delete' }], replace: 'no' }],
  ['export_html', { path: 'p'.repeat(1001), replace: 1 }],
  ['nope', {}],
];

/** Everything an AI app of one kind sees, through the official client. */
async function session(command, args, app, mode) {
  const c = new Client({ name: mode === 'auto' ? 'claude-code' : 'claude-ai', version: '1' }, { versionNegotiation: { mode } });
  await c.connect(new StdioClientTransport({ command, args, env: app.env, stderr: 'inherit' }));
  const seen = {
    protocol: c.getNegotiatedProtocolVersion?.(),
    instructions: c.getInstructions(),
    capabilities: c.getServerCapabilities(),
    server: { ...c.getServerVersion(), version: '' },
    tools: (await c.listTools()).tools,
    results: [],
  };
  const call = async (name, args) => {
    try {
      const r = await c.callTool({ name, arguments: args });
      delete r._meta;
      return r;
    } catch (e) {
      return { thrown: e.message, code: e.code };
    }
  };
  for (const [name, args] of calls) seen.results.push(await call(name, args));
  app.shut(); // the app is closed, or does not let AI apps connect
  seen.results.push(await call('outline', {}));
  app.open();
  await c.close();
  return seen;
}

/** Lines written as they are, for what the client never sends. Answers are matched by id. */
async function raw(command, args, app, lines) {
  const p = spawn(command, args, { env: app.env, stdio: ['pipe', 'pipe', 'inherit'] });
  let out = '';
  p.stdout.on('data', (d) => (out += d));
  for (const line of lines) {
    p.stdin.write((typeof line === 'string' ? line : JSON.stringify(line)) + '\n');
    await new Promise((r) => setTimeout(r, 30));
  }
  // Ending the input drops what is still waiting, so wait until nothing more has come for a while. A busy machine can
  // take long to start Node.js.
  for (let seen = -1; !out || seen !== out.length; ) {
    seen = out.length;
    await new Promise((r) => setTimeout(r, 500));
  }
  p.stdin.end();
  await new Promise((r) => p.on('close', r));
  return out
    .trim()
    .split('\n')
    .map((l) => JSON.parse(l, (k, v) => (k === 'version' ? '' : v)))
    .sort((a, b) => String(a.id).localeCompare(String(b.id)));
}

const meta = {
  'io.modelcontextprotocol/protocolVersion': '2026-07-28',
  'io.modelcontextprotocol/clientInfo': { name: 'claude-code', version: '1' },
  'io.modelcontextprotocol/clientCapabilities': {},
};
let id = 0;
const q = (method, params) => ({ jsonrpc: '2.0', id: ++id, method, ...(params ? { params } : {}) });
const hello = (v) => q('initialize', { protocolVersion: v, capabilities: {}, clientInfo: { name: 'claude-ai', version: '1' } });
const outline = (more) => q('tools/call', { name: 'outline', arguments: {}, ...more });
const scripts = {
  'an older app': [q('ping'), hello('2025-11-25'), { jsonrpc: '2.0', method: 'notifications/initialized' }, q('ping'), outline(), 'not json',
    q('resources/list'), q('prompts/list'), q('logging/setLevel', { level: 'info' }), q('server/discover', { _meta: meta }), hello('2099-01-01'),
    { id: 900, method: 'ping' }, { jsonrpc: '2.0', id: null, method: 'ping' }, [q('ping')], { jsonrpc: '2.0', id: 'text', method: 'ping' }],
  'the oldest version': [hello('2024-11-05'), outline()],
  'a newer app': [q('server/discover', { _meta: meta }), q('tools/list', { _meta: meta }), outline({ _meta: meta }), q('ping', { _meta: meta }), q('ping'),
    q('tools/list'), hello('2025-11-25'), q('initialize', { _meta: meta }), q('nope', { _meta: meta }),
    q('subscriptions/listen', { _meta: meta, notifications: { toolsListChanged: true, promptsListChanged: true } })],
  'a version from the future': [q('server/discover', { _meta: { ...meta, 'io.modelcontextprotocol/protocolVersion': '2030-01-01' } }), q('server/discover'), hello('2025-11-25'), outline()],
  'a look, then the older way': [q('server/discover', { _meta: meta }), hello('2025-06-18'), outline()],
};

const apps = [await pretend('today'), await pretend('rust')];
const servers = [today, [rust]];
let failed = false;
const same = (what, a, b) => {
  try {
    assert.deepStrictEqual(b, a);
    console.log('ok   ' + what);
  } catch (e) {
    failed = true;
    console.log('FAIL ' + what + '\n' + e.message.slice(0, 3000));
  }
};
try {
  for (const mode of ['auto', 'legacy']) {
    const both = [];
    for (const [i, [command, ...args]] of servers.entries()) both.push(await session(command, args, apps[i], mode));
    for (const key of Object.keys(both[0])) same(`${mode} (${both[0].protocol}): ${key}`, both[0][key], both[1][key]);
  }
  for (const [name, lines] of Object.entries(scripts)) {
    const both = [];
    for (const [i, [command, ...args]] of servers.entries()) both.push(await raw(command, args, apps[i], lines));
    same('line by line, ' + name, both[0], both[1]);
  }
  same('what the app was asked', apps[0].asked, apps[1].asked);

  // How long a server takes from its start to its first answer.
  for (const [name, [command, ...args]] of [['today', today], ['rust', [rust]]]) {
    const times = [];
    for (let i = 0; i < 21; i++) {
      const t = process.hrtime.bigint();
      spawnSync(command, args, { input: JSON.stringify(hello('2025-11-25')) + '\n', env: apps[0].env });
      times.push(Number(process.hrtime.bigint() - t) / 1e6);
    }
    console.log(`start to first answer, ${name}: ${times.sort((a, b) => a - b)[10].toFixed(1)} ms`);
  }

  if (process.argv[2] === 'app') {
    // test/mcp.mjs as it is, but for the program it starts: a copy of the Rust server in the settings folder's mcp
    // folder, where the app puts server.cjs.
    const copy = "path.join(path.dirname(file), 'infinigram')";
    const swapped = fs
      .readFileSync(path.join(root, 'test', 'mcp.mjs'), 'utf8')
      .replace("fileURLToPath(new URL('..', import.meta.url))", JSON.stringify(root))
      .replace(
        'new StdioClientTransport({ command: process.execPath, args: [file],',
        // The first client makes the copy; a program that is running cannot be written over.
        `new StdioClientTransport({ command: (fs.existsSync(${copy}) || fs.copyFileSync(${JSON.stringify(rust)}, ${copy}), ${copy}), args: [],`,
      );
    assert(swapped.includes(JSON.stringify(rust)), 'test/mcp.mjs starts its server in another way now');
    const script = path.join(root, 'rust', 'target', 'mcp-app-test.mjs');
    fs.writeFileSync(script, swapped);
    console.log('--- test/mcp.mjs with the Rust server ---');
    const r = spawnSync(process.execPath, [script], { stdio: 'inherit', timeout: 180000 });
    fs.rmSync(script);
    failed ||= r.status !== 0;
  }
} finally {
  for (const a of apps) a.server.close();
  fs.rmSync(dir, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
