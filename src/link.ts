// Answers what AI apps ask through the MCP server, and the window that sets them up.
import { find, locate, outline, pathOf, read, tag } from './ask';
import { fly, stop } from './camera';
import type { Answer, Ask } from './desktop';
import { pictureOf } from './paint';
import { toast } from './panels';
import { pointer } from './pointer';
import type { Edit } from './propose';
import { decided, latest, pending, suggest } from './review';
import { fileName, toHtml } from './share';
import { real, store } from './store';
import { $ } from './util';

const NAMES: Record<string, string> = { 'claude-code': 'Claude Code', 'claude-ai': 'Claude Desktop' };
const who = (client: string) => NAMES[client] ?? (client.slice(0, 40) || 'An AI app');
const text = (v: unknown) => (typeof v === 'string' ? v : '');

function status(): string {
  const s = latest();
  if (!s) return 'Nothing has been suggested since the app was opened.';
  const what = {
    waiting: 'is waiting for the person to accept or reject it in the app. The diagram has not changed.',
    accepted: 'was accepted. The diagram now has those changes.',
    rejected: 'was rejected. The diagram did not change. Ask the person what they would like instead.',
    dropped: 'is gone, and the diagram did not change. ' + (s.why ?? ''),
  };
  return `Suggestion ${s.id} ${what[s.state]}`;
}

async function answer({ tool, args, client }: Ask): Promise<Answer> {
  const D = real(),
    at = (v: unknown) => (text(v).trim() ? locate(D, text(v)) : D.root);
  switch (tool) {
    case 'outline':
      return { text: outline(D, at(args.box), Math.min(Math.max(Number(args.depth) || 2, 1), 6)) };
    case 'find':
      return { text: find(D, text(args.text), text(args.type)) };
    case 'read':
      return { text: read(D, at(args.box)) };
    case 'picture': {
      const plan = pending(),
        d = plan?.D ?? D,
        n = text(args.box).trim() ? locate(d, text(args.box)) : d.root;
      const url = await pictureOf(d, n, plan?.marks ?? null);
      return {
        text: pathOf(d, n) + (plan ? '. This includes the suggestion that is waiting, marked + ~ → and ×.' : '.'),
        image: url.slice(url.indexOf(',') + 1),
      };
    }
    case 'show': {
      const n = at(args.box);
      if (pointer.drag || document.querySelector('dialog[open]'))
        throw new Error('The person is in the middle of something in the app. Try again later.');
      const seen = store.D.byId.get(n.id) ?? store.D.root;
      stop();
      void fly(seen);
      return { text: `The app now shows ${tag(n)}.` };
    }
    case 'suggest_changes': {
      const old = pending();
      if (old && !args.replace)
        throw new Error(
          'A suggestion is still waiting for the person. Set replace to true to put this one in its place, or wait for their answer.',
        );
      const s = suggest(args.changes as Edit[], text(args.summary), who(client));
      return {
        text: `Suggestion ${s.id} is now shown in the app. The diagram has not changed: the person has to accept it.\n${s.plan.lines.map((l) => '- ' + l).join('\n')}\n${s.plan.notes.map((l) => l + '\n').join('')}\nUse picture to check how it looks, and suggestion_status to see what the person decides.`,
      };
    }
    case 'suggestion_status':
      await decided(Math.min(Math.max(Number(args.wait_seconds) || 0, 0), 50));
      return { text: status() };
    case 'export_html': {
      const file = await window.desktop!.place(
        await toHtml(),
        fileName(),
        text(args.path).trim(),
        args.replace === true,
      );
      toast(`${who(client)} saved this diagram as ${file}`);
      return {
        text: `Saved the whole diagram as ${file}. It opens in any browser, offline, and cannot be edited.${pending() ? ' The suggestion that is waiting is not in it.' : ''}`,
      };
    }
    default:
      throw new Error('This version of the app does not know that request. Update the app or the MCP server.');
  }
}

export function initLink() {
  window.desktop?.onAsk(async (a) => {
    try {
      return await answer(a);
    } catch (err) {
      return {
        text: ((err as Error).message || 'That did not work.').replace(
          /^Error invoking remote method '\w+': (Error: )?/,
          '',
        ),
        error: true,
      };
    }
  });
}

export async function openConnect() {
  const { desktop } = window,
    d = $<HTMLDialogElement>('connect');
  if (!desktop || d.open) return;
  const { allowed, command } = await desktop.ai(),
    box = $<HTMLInputElement>('callow');
  $('ccommand').textContent = command;
  box.checked = allowed;
  box.onchange = () => void desktop.allowAi(box.checked);
  $('ccopy').onclick = () =>
    navigator.clipboard.writeText(command).then(
      () => ($('ccopy').textContent = 'Copied'),
      () => ($('ccopy').textContent = 'Select the text above and copy it'),
    );
  $('ccopy').textContent = 'Copy the command';
  $('copen').onclick = async () => {
    if (await desktop.addToClaude('open')) {
      d.close();
      toast('Claude Desktop did not open. Use "Show the file" and drag it into the Claude Desktop window.');
    }
  };
  $('cshow').onclick = () => void desktop.addToClaude('show');
  $('cclose').onclick = () => d.close();
  d.showModal();
}
