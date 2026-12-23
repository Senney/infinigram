import { contextBridge, ipcRenderer as r } from 'electron';
import type { Desktop } from '../src/desktop';

const api: Desktop = {
  start: () => r.invoke('start'),
  recent: () => r.invoke('recent'),
  open: (path) => r.invoke('open', path),
  save: (text, name, as) => r.invoke('save', text, name, as),
  export: (bytes, name) => r.invoke('export', bytes, name),
  draft: (text) => r.invoke('draft', text),
  dirty: (d) => r.send('dirty', d),
  forget: () => r.send('forget'),
  onCommand: (f) => void r.on('command', (_, c) => f(c)),
  onOpen: (f) => void r.on('open-path', (_, p) => f(p)),
};
contextBridge.exposeInMainWorld('desktop', api);
