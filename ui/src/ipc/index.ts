// The typed IPC map: every command and event the UI uses, with the payload
// types ts-rs generates from the Rust structs (./generated, refreshed by
// `cargo test`). Adding a command means adding it here AND in
// app/src/commands.rs; a mismatch fails the typecheck or the tests.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AppInfo } from './generated/AppInfo';
import type { BarStatus } from './generated/BarStatus';
import type { KeyCheck } from './generated/KeyCheck';
import type { KeyState } from './generated/KeyState';
import type { TypingEnded } from './generated/TypingEnded';
import type { TypingResult } from './generated/TypingResult';

export type { AppInfo, BarStatus, KeyCheck, KeyState, TypingEnded, TypingResult };

/** Command name → [arguments, result]. */
export interface Commands {
  app_info: [Record<string, never>, AppInfo];
  key_state: [Record<string, never>, KeyState];
  key_save: [{ key: string }, KeyState];
  key_clear: [Record<string, never>, KeyState];
  key_check: [Record<string, never>, KeyCheck];
  bar_get: [Record<string, never>, BarStatus];
  bar_show: [Record<string, never>, BarStatus];
  bar_hide: [Record<string, never>, BarStatus];
  typing_begin: [Record<string, never>, TypingResult];
  typing_end: [Record<string, never>, TypingResult];
  region_open: [Record<string, never>, null];
  region_close: [Record<string, never>, null];
}

/** Event name → payload. Must match app/src/ipc.rs `events`. */
export interface Events {
  'bar://state': BarStatus;
  'typing://ended': TypingEnded;
  'key://checked': KeyCheck;
}

export function invoke<C extends keyof Commands>(cmd: C, ...args: Commands[C][0] extends Record<string, never> ? [] : [Commands[C][0]]): Promise<Commands[C][1]> {
  return tauriInvoke<Commands[C][1]>(cmd, args[0] as Record<string, unknown> | undefined);
}

export function listen<E extends keyof Events>(event: E, handler: (payload: Events[E]) => void): Promise<UnlistenFn> {
  return tauriListen<Events[E]>(event, (e) => handler(e.payload));
}
