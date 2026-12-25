// The small notice that a new version is ready, and the two update entries in the menu. Desktop app only.
import type { Update } from './desktop';
import { toast } from './panels';
import { $ } from './util';

let now: Update | null = null,
  dismissed = '';

function show(u: Update) {
  now = u;
  const ready = u.phase === 'ready';
  $('update').hidden = !(ready || u.phase === 'manual') || dismissed === u.phase + u.version;
  $('update').title = ready
    ? `Infinigram ${u.version} installs when you close the app.`
    : `You have version ${u.current}.`;
  $('utext').textContent = ready ? 'Update ready' : `Version ${u.version} is out`;
  $('ugo').textContent = ready ? 'Restart now' : 'Download';
  $('mupdate').textContent = ready ? `Restart to update to ${u.version}` : 'Check for updates';
  $<HTMLInputElement>('mauto').checked = u.auto;
}
function go() {
  if (now?.phase === 'ready') window.desktop?.restartToUpdate();
  else window.desktop?.updatePage();
}

/** From the menu: always says what came of it. */
export async function askUpdate() {
  const { desktop } = window;
  if (!desktop) return;
  if (now?.phase === 'ready') return desktop.restartToUpdate();
  dismissed = '';
  if (now?.phase === 'downloading') return toast(`Version ${now.version} is downloading.`);
  let told = false;
  asking = (u) => {
    if (u.phase !== 'downloading' || told) return;
    told = true;
    toast(`Version ${u.version} is downloading. You can keep working.`);
  };
  toast('Looking for a newer version…');
  const u = await desktop.checkForUpdate();
  asking = null;
  show(u);
  if (u.phase === 'newest') toast(`You have the newest version, ${u.current}.`);
  else if (u.phase === 'failed')
    toast(
      told
        ? 'The update could not be downloaded. Please try again later.'
        : 'GitHub could not be reached to look for updates.',
    );
}
let asking: ((u: Update) => void) | null = null;

export function initUpdate() {
  const { desktop } = window;
  if (!desktop) return;
  $('mupdates').hidden = false;
  $('ugo').onclick = go;
  $('uclose').onclick = () => {
    dismissed = now!.phase + now!.version;
    $('update').hidden = true;
  };
  $('mauto').onchange = () => desktop.autoUpdate($<HTMLInputElement>('mauto').checked);
  desktop.onUpdate((u) => {
    show(u);
    asking?.(u);
  });
  void desktop.update().then(show);
}
