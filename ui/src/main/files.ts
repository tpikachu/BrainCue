// Files into the app: drag and drop anywhere on the window (Tauri's window
// drop events carry real paths; the page's own drop events don't), and the
// file-open dialog. Isolated here so tests can replace both.
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';

export interface Drop {
  kind: 'enter' | 'leave' | 'drop';
  paths: string[];
  /** Where it was dropped, in CSS pixels of the page. */
  x: number;
  y: number;
}

/** Subscribe to file drops on this window; returns an unsubscribe. */
export async function onFileDrop(cb: (d: Drop) => void): Promise<() => void> {
  const scale = window.devicePixelRatio || 1;
  return getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    if (p.type === 'enter') cb({ kind: 'enter', paths: p.paths, x: p.position.x / scale, y: p.position.y / scale });
    else if (p.type === 'leave') cb({ kind: 'leave', paths: [], x: 0, y: 0 });
    else if (p.type === 'drop') cb({ kind: 'drop', paths: p.paths, x: p.position.x / scale, y: p.position.y / scale });
  });
}

export const DOC_FILTER = [{ name: 'Documents', extensions: ['pdf', 'docx', 'txt'] }];

/** The file-open dialog. Returns the chosen paths (none if cancelled). */
export async function browse(multiple: boolean): Promise<string[]> {
  const r = await open({ multiple, directory: false, filters: DOC_FILTER });
  if (r == null) return [];
  return Array.isArray(r) ? r : [r];
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
