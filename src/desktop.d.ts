// What the desktop shell offers the page. In a browser, window.desktop is missing.
export interface Opened {
  name: string;
  path: string;
  text: string;
}
export interface Recent {
  name: string;
  path: string;
}
export type Command =
  | 'new'
  | 'open'
  | 'save'
  | 'saveas'
  | 'undo'
  | 'redo'
  | 'sql'
  | 'svg'
  | 'png'
  | 'html'
  | 'find'
  | 'fit'
  | 'tidy'
  | 'keys'
  | 'connect'
  | 'update';
/** A request from an AI app, passed on by the MCP server. */
export interface Ask {
  tool: string;
  args: Record<string, unknown>;
  /** What the AI app calls itself. */
  client: string;
}
export interface Answer {
  text: string;
  /** A PNG, in base64. */
  image?: string;
  error?: boolean;
}
export interface AiSetup {
  allowed: boolean;
  /** What to type to add the MCP server to Claude Code. */
  command: string;
}
export interface Update {
  /** ready: downloaded, and installed when the app closes. manual: this copy cannot update itself, so get it from the web. */
  phase: 'idle' | 'checking' | 'newest' | 'downloading' | 'ready' | 'manual' | 'failed';
  /** The newest version known. */
  version: string;
  /** The version that is running. */
  current: string;
  /** Look for updates without being asked. */
  auto: boolean;
}
export interface Desktop {
  /** What to show at launch: work that was never saved, or else the file that was open. */
  start(): Promise<{ draft?: string; dirty?: boolean; file?: Opened } | null>;
  recent(): Promise<Recent[]>;
  open(path?: string): Promise<Opened | null>;
  save(text: string, name: string, as: boolean): Promise<string | null>;
  export(bytes: Uint8Array, name: string): Promise<string | null>;
  /** Saves an exported page without asking, for an AI app. Resolves to its full path. Rules are in electron/place.ts. */
  place(html: string, name: string, path: string, replace: boolean): Promise<string>;
  /** Keeps unsaved work safe from a crash. */
  draft(text: string): Promise<void>;
  dirty(d: boolean): void;
  /** The open diagram no longer belongs to a file. */
  forget(): void;
  /** The save asked for while closing the window is done. */
  onCommand(f: (c: Command) => void): void;
  onOpen(f: (path: string) => void): void;
  /** Answers what AI apps ask about the open diagram. */
  onAsk(f: (a: Ask) => Promise<Answer>): void;
  ai(): Promise<AiSetup>;
  allowAi(on: boolean): Promise<void>;
  /** Hands the extension to Claude Desktop, or shows where its file is. Resolves to what went wrong, if anything. */
  addToClaude(how: 'open' | 'show'): Promise<string>;
  update(): Promise<Update>;
  /** Resolves when an update is downloaded, or when there is none. */
  checkForUpdate(): Promise<Update>;
  autoUpdate(on: boolean): void;
  restartToUpdate(): void;
  /** Opens the download page in the browser. */
  updatePage(): void;
  onUpdate(f: (u: Update) => void): void;
}
declare global {
  interface Window {
    desktop?: Desktop;
    claude?: { use?(name: string): Promise<{ save(f: { filename: string; data: string | Blob }): Promise<unknown> }> };
  }
}
