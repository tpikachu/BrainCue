// Test stand-in for ../main/files: drops and the file dialog without Tauri.
// Use with: vi.mock('../main/files', () => import('../test/filesMock'))
import type { Drop } from '../main/files';

let listener: ((d: Drop) => void) | null = null;
let picks: string[][] = [];

export const DOC_FILTER = [{ name: 'Documents', extensions: ['pdf', 'docx', 'txt'] }];

export async function onFileDrop(cb: (d: Drop) => void): Promise<() => void> {
  listener = cb;
  return () => {
    if (listener === cb) listener = null;
  };
}

export async function browse(_multiple: boolean): Promise<string[]> {
  return picks.shift() ?? [];
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** What the next file dialog returns. */
export function willPick(...paths: string[]) {
  picks.push(paths);
}

/** Drop files on the window at (x, y). */
export function dropFiles(paths: string[], x = 10, y = 10) {
  listener?.({ kind: 'enter', paths, x, y });
  listener?.({ kind: 'drop', paths, x, y });
}

export function resetFiles() {
  picks = [];
}
