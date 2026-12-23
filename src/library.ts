// The built-in shapes. Vendor-neutral on purpose.
import type { Kind, Shape } from './model';

/** Label, icon, what it becomes, then optionally shape, colour and height over width. */
export type LibraryRow = [string, string, string, string?, string?, number?];
/** Something that can be placed on the canvas. */
export interface LibraryItem {
  name: string;
  kind: Kind;
  icon?: string;
  img?: string;
  src?: string;
  shape?: Shape;
  color?: string;
  ratio?: number;
  /** Shown with an icon in the list, but placed without one. */
  plain?: boolean;
}
export const KINDS: Record<Kind, string> = {
  system: 'System',
  app: 'App',
  service: 'Service',
  component: 'Component',
  class: 'Class',
  field: 'Field',
  method: 'Method',
  step: 'Step',
  state: 'State',
  database: 'Database',
  table: 'Table',
  column: 'Column',
  queue: 'Queue',
  external: 'External system',
  actor: 'Person',
  group: 'Boundary',
  note: 'Sticky note',
  text: 'Text',
  ink: 'Drawing',
};
/** What a box drawn inside each kind starts out as. */
export const NEXT: Partial<Record<Kind, Kind>> = {
  system: 'service',
  group: 'service',
  app: 'component',
  service: 'component',
  component: 'class',
  class: 'method',
  method: 'step',
  step: 'step',
  database: 'table',
  table: 'column',
  column: 'state',
  state: 'state',
};
/** Drawn as one line: name on the left, type on the right. */
export const isRow = (k: Kind) => k === 'field' || k === 'method' || k === 'column';
/** These hold nothing, so they never open. */
export const isLeaf = (k: Kind) => k === 'note' || k === 'text' || k === 'ink';
export const plural = (w: string, n: number) =>
  n === 1
    ? w
    : /(ss|x|ch)$/.test(w)
      ? w + 'es'
      : /person$/.test(w)
        ? 'people'
        : /ary$/.test(w)
          ? w.slice(0, -1) + 'ies'
          : w + 's';

export const LIBRARY: [string, LibraryRow[]][] = [
  [
    'Basics',
    [
      ['Box', 'square', 'component'],
      ['Rounded', 'circle-dot', 'state', 'pill'],
      ['Circle', 'circle', 'component', 'ellipse', '', 1],
      ['Diamond', 'diamond', 'step', 'diamond', '', 0.8],
      ['Hexagon', 'hexagon', 'component', 'hexagon'],
      ['Slanted', 'code', 'step', 'slant'],
      ['Boundary', 'square-dashed', 'group', '', '', 0.7],
      ['Sticky note', 'sticky-note', 'note', '', '', 0.9],
    ],
  ],
  [
    'People and apps',
    [
      ['User', 'user', 'actor', 'icon', '', 1],
      ['Team', 'users', 'actor', 'icon', '', 1],
      ['Browser', 'app-window', 'app'],
      ['Mobile app', 'smartphone', 'app'],
      ['Desktop app', 'monitor', 'app'],
      ['Terminal', 'terminal', 'app'],
      ['Device', 'cpu', 'app'],
    ],
  ],
  [
    'Compute',
    [
      ['Service', 'server', 'service'],
      ['Container', 'container', 'service'],
      ['Function', 'zap', 'component'],
      ['Worker', 'cog', 'component'],
      ['Scheduled job', 'clock', 'component'],
      ['Workflow', 'workflow', 'component'],
      ['Virtual machine', 'box', 'service'],
      ['AI model', 'brain', 'service'],
    ],
  ],
  [
    'Data',
    [
      ['Database', 'database', 'database', 'cylinder'],
      ['Cache', 'memory-stick', 'database', 'cylinder', 'red'],
      ['Object storage', 'archive', 'component'],
      ['File store', 'folder', 'component'],
      ['Search index', 'search', 'component'],
      ['Warehouse', 'warehouse', 'database', 'cylinder'],
      ['Table', 'table-2', 'table'],
      ['Column', 'columns-3', 'column', '', '', 0.12],
    ],
  ],
  [
    'Messaging',
    [
      ['Queue', 'list-ordered', 'queue', 'slant'],
      ['Topic', 'radio', 'queue', 'slant'],
      ['Stream', 'waypoints', 'queue', 'slant'],
      ['Webhook', 'webhook', 'component'],
      ['Email', 'mail', 'component'],
      ['Notification', 'bell', 'component'],
    ],
  ],
  [
    'Network',
    [
      ['API gateway', 'door-open', 'service'],
      ['Load balancer', 'split', 'service'],
      ['CDN', 'globe', 'service'],
      ['DNS', 'route', 'service'],
      ['Firewall', 'brick-wall-shield', 'service'],
      ['Internet', 'cloud', 'external', 'icon', '', 0.8],
      ['Network', 'network', 'group', '', '', 0.7],
      ['External', 'plug', 'external'],
    ],
  ],
  [
    'Security and operations',
    [
      ['Identity', 'id-card', 'service'],
      ['Secrets', 'key-round', 'service'],
      ['Monitoring', 'activity', 'service'],
      ['Logs', 'scroll-text', 'service'],
      ['Dashboard', 'chart-line', 'app'],
    ],
  ],
  [
    'Code and logic',
    [
      ['Component', 'component', 'component'],
      ['Class', 'braces', 'class', '', '', 1],
      ['Method', 'code', 'method', '', '', 0.22],
      ['Field', 'circle-dot', 'field', '', '', 0.08],
      ['Step', 'play', 'step'],
      ['Decision', 'git-fork', 'step', 'diamond', '', 0.8],
      ['Start', 'circle-play', 'state', 'pill', 'green', 0.45],
      ['End', 'circle-stop', 'state', 'pill', 'red', 0.45],
    ],
  ],
];

// Colours a person can pick: [fill in light theme, fill in dark theme, line in light theme, line in dark theme]
export const COLORS: Record<string, [string, string, string, string]> = {
  yellow: ['#ffe08a', '#5c4710', '#94680a', '#f0c04a'],
  red: ['#ffd0c4', '#5e2618', '#c8371e', '#ff7a5e'],
  plum: ['#ead3ee', '#4d2a55', '#8a3a9c', '#dc9bea'],
  blue: ['#cfe0fb', '#1f3a66', '#2257c4', '#8db4ff'],
  teal: ['#bfe0e2', '#164a50', '#0f6b76', '#67c5cf'],
  green: ['#cfe8c4', '#2a4a22', '#2f7a1f', '#8bd177'],
  dark: ['#2b2825', '#0b0a09', '#171513', '#f1eeea'],
};
