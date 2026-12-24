// Puts a diagram and the viewer together as one HTML file that needs nothing else.
import iconData from './icons.json';
import type { Asset, Box, Diagram } from './model';

/** The viewer, ready to go inside a page. Made by build/viewer.ts. */
export interface Viewer {
  script: string;
  /** SHA-256 of the script, in base64. */
  hash: string;
  style: string;
  body: string;
  licenses: string;
}

const ICONS = iconData as unknown as Record<string, [string, string]>;
const escape = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

/** The diagram with only the icons and pictures that it shows. Pictures nobody placed stay private. */
export function contents(D: Diagram) {
  const icons: typeof ICONS = {},
    assets: Record<string, Asset> = {};
  const visit = (n: Box) => {
    if (n.icon && ICONS[n.icon]) icons[n.icon] = [ICONS[n.icon][0], ''];
    if (n.img && D.assets[n.img]) assets[n.img] = D.assets[n.img];
    n.kids.forEach(visit);
  };
  visit(D.root);
  return { ...D.toJSON(), assets, icons };
}

export function page(D: Diagram, viewer: Viewer, fonts: string): string {
  // The browser itself then refuses anything from the network, and any script but this one.
  const rules = `default-src 'none'; script-src 'sha256-${viewer.hash}'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'`;
  // Without any <, no text in the diagram can end the script element that holds it.
  const data = JSON.stringify(contents(D)).replace(/</g, '\\u003c');
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${rules}">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="generator" content="Infinigram">
<title>${escape(D.root.name || 'Diagram')}</title>
<!--
${viewer.licenses}
-->
<style>${fonts}${viewer.style}</style>
</head>
<body>
${viewer.body}
<script type="application/json" id="diagram">${data}</script>
<script>${viewer.script}</script>
</body>
</html>
`;
}
