// The private line between the app and the MCP server on the same computer. It is a named pipe on Windows and a socket
// file elsewhere, never a network port. The address and a password are in a file that only this person's account can read.
import { randomBytes, timingSafeEqual } from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import type { Answer, Ask } from '../src/desktop';

const LIMIT = 4_000_000;
let server: net.Server | null = null,
  note = '';

export function stopLink() {
  if (!server) return;
  server.close();
  server = null;
  fs.rmSync(note, { force: true });
}

export async function startLink(dir: string, ask: (a: Ask) => Promise<Answer>) {
  if (server) return;
  const token = randomBytes(32).toString('hex'),
    address =
      process.platform === 'win32'
        ? `\\\\.\\pipe\\infinite-zoom-${randomBytes(12).toString('hex')}`
        : path.join(dir, 'link.sock');
  if (process.platform !== 'win32') fs.rmSync(address, { force: true });
  const s = (server = net.createServer((c) => {
    let got = '';
    c.setEncoding('utf8');
    c.setTimeout(80000, () => c.destroy());
    c.on('error', () => {});
    c.on('data', (part: string) => {
      got += part;
      if (got.length > LIMIT) return c.destroy();
      const end = got.indexOf('\n');
      if (end < 0) return;
      c.removeAllListeners('data');
      void reply(got.slice(0, end)).then((a) => (a ? c.end(JSON.stringify(a) + '\n') : c.destroy()));
    });
  }));
  const reply = async (line: string): Promise<Answer | null> => {
    try {
      const m = JSON.parse(line),
        given = Buffer.from(String(m.token)),
        right = Buffer.from(token);
      if (given.length !== right.length || !timingSafeEqual(given, right)) return null;
      return await ask({ tool: String(m.tool), args: m.args ?? {}, client: String(m.client ?? '') });
    } catch {
      return null;
    }
  };
  await new Promise<void>((ok, no) => {
    s.once('error', no);
    s.listen(address, ok);
  }).catch((err) => {
    server = null;
    throw err;
  });
  s.on('error', () => {});
  if (process.platform !== 'win32') fs.chmodSync(address, 0o600);
  note = path.join(dir, 'link.json');
  fs.rmSync(note, { force: true });
  fs.writeFileSync(note, JSON.stringify({ address, token }), { mode: 0o600 });
}
