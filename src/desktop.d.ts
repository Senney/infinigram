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
  'new' | 'open' | 'save' | 'saveas' | 'undo' | 'redo' | 'sql' | 'svg' | 'png' | 'find' | 'fit' | 'tidy' | 'keys';
export interface Desktop {
  /** What to show at launch: work that was never saved, or else the file that was open. */
  start(): Promise<{ draft?: string; dirty?: boolean; file?: Opened } | null>;
  recent(): Promise<Recent[]>;
  open(path?: string): Promise<Opened | null>;
  save(text: string, name: string, as: boolean): Promise<string | null>;
  export(bytes: Uint8Array, name: string): Promise<string | null>;
  /** Keeps unsaved work safe from a crash. */
  draft(text: string): Promise<void>;
  dirty(d: boolean): void;
  /** The open diagram no longer belongs to a file. */
  forget(): void;
  /** The save asked for while closing the window is done. */
  onCommand(f: (c: Command) => void): void;
  onOpen(f: (path: string) => void): void;
}
declare global {
  interface Window {
    desktop?: Desktop;
    claude?: { use?(name: string): Promise<{ save(f: { filename: string; data: string | Blob }): Promise<unknown> }> };
  }
}
