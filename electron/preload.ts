import { contextBridge, ipcRenderer as r } from 'electron';
import type { Desktop } from '../src/desktop';

const api: Desktop = {
  start: () => r.invoke('start'),
  recent: () => r.invoke('recent'),
  open: (path) => r.invoke('open', path),
  save: (text, name, as) => r.invoke('save', text, name, as),
  export: (bytes, name) => r.invoke('export', bytes, name),
  place: (html, name, path, replace) => r.invoke('place', html, name, path, replace),
  draft: (text) => r.invoke('draft', text),
  dirty: (d) => r.send('dirty', d),
  forget: () => r.send('forget'),
  onCommand: (f) => void r.on('command', (_, c) => f(c)),
  onAsk: (f) =>
    void r.on('ask', async (_, id, a) => {
      const answer = await f(a).catch((err) => ({ text: String(err?.message ?? err), error: true }));
      r.send('answer', id, answer);
    }),
  ai: () => r.invoke('ai'),
  allowAi: (on) => r.invoke('allow-ai', on),
  addToClaude: (how) => r.invoke('add-to-claude', how),
  update: () => r.invoke('update'),
  checkForUpdate: () => r.invoke('update-check'),
  autoUpdate: (on) => r.send('update-auto', on),
  restartToUpdate: () => r.send('update-restart'),
  updatePage: () => r.send('update-page'),
  onUpdate: (f) => void r.on('update', (_, u) => f(u)),
  onOpen: (f) => void r.on('open-path', (_, p) => f(p)),
};
contextBridge.exposeInMainWorld('desktop', api);
