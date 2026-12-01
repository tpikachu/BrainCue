// The typed IPC map: every command and event the UI uses, with the payload
// types ts-rs generates from the Rust structs (./generated, refreshed by
// `cargo test`). Adding a command means adding it here AND in
// app/src/lib.rs's handler list; app/tests/ipc_map.rs fails on a mismatch.
//
// Command ARGUMENT names are camelCase here (Tauri maps them to the Rust
// snake_case parameters); payload FIELDS keep their Rust (snake_case) names.
import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AddResult } from './generated/AddResult';
import type { AnswerPath } from './generated/AnswerPath';
import type { AnswerView } from './generated/AnswerView';
import type { CardState } from './generated/CardState';
import type { CardUpdate } from './generated/CardUpdate';
import type { PrepareProgress } from './generated/PrepareProgress';
import type { SetStatus } from './generated/SetStatus';
import type { SourceRef } from './generated/SourceRef';
import type { AnswerStructure } from './generated/AnswerStructure';
import type { AppInfo } from './generated/AppInfo';
import type { BarStatus } from './generated/BarStatus';
import type { Boot } from './generated/Boot';
import type { Choice } from './generated/Choice';
import type { DocKind } from './generated/DocKind';
import type { Document } from './generated/Document';
import type { FirstRunResult } from './generated/FirstRunResult';
import type { KeyCheck } from './generated/KeyCheck';
import type { KeyState } from './generated/KeyState';
import type { LiveSession } from './generated/LiveSession';
import type { Options } from './generated/Options';
import type { Profile } from './generated/Profile';
import type { ResponseLength } from './generated/ResponseLength';
import type { Scenario } from './generated/Scenario';
import type { ScreenshotReplies } from './generated/ScreenshotReplies';
import type { SessionKind } from './generated/SessionKind';
import type { SessionSetup } from './generated/SessionSetup';
import type { SessionSummary } from './generated/SessionSummary';
import type { Settings } from './generated/Settings';
import type { SetupMode } from './generated/SetupMode';
import type { Shortcuts } from './generated/Shortcuts';
import type { SpeechRecognition } from './generated/SpeechRecognition';
import type { TextResult } from './generated/TextResult';
import type { TypingEnded } from './generated/TypingEnded';
import type { TypingResult } from './generated/TypingResult';

export type {
  AddResult,
  AnswerPath,
  AnswerView,
  CardState,
  CardUpdate,
  PrepareProgress,
  SetStatus,
  SourceRef,
  AnswerStructure,
  AppInfo,
  BarStatus,
  Boot,
  Choice,
  DocKind,
  Document,
  FirstRunResult,
  KeyCheck,
  KeyState,
  LiveSession,
  Options,
  Profile,
  ResponseLength,
  Scenario,
  ScreenshotReplies,
  SessionKind,
  SessionSetup,
  SessionSummary,
  Settings,
  SetupMode,
  Shortcuts,
  SpeechRecognition,
  TextResult,
  TypingEnded,
  TypingResult,
};

type None = Record<string, never>;

/** Command name → [arguments, result]. */
export interface Commands {
  app_info: [None, AppInfo];
  key_state: [None, KeyState];
  key_save: [{ key: string }, KeyState];
  key_clear: [None, KeyState];
  key_check: [None, KeyCheck];
  bar_get: [None, BarStatus];
  bar_show: [None, BarStatus];
  bar_hide: [None, BarStatus];
  typing_begin: [None, TypingResult];
  typing_end: [None, TypingResult];
  region_open: [None, null];
  region_close: [None, null];
  boot: [None, Boot];
  options: [None, Options];
  first_run: [{ name: string; key: string; resume: string | null; skipCheck: boolean }, FirstRunResult];
  profile_create: [{ name: string }, Profile];
  profile_rename: [{ id: number; name: string }, Profile];
  profile_delete: [{ id: number }, Profile[]];
  profile_select: [{ id: number }, Profile];
  profiles_list: [None, Profile[]];
  docs_list: [{ profileId: number }, Document[]];
  docs_add: [{ profileId: number; paths: string[] }, AddResult[]];
  docs_rename: [{ id: number; name: string }, Document];
  docs_remove: [{ id: number }, null];
  file_text: [{ path: string }, TextResult];
  sessions_recent: [{ profileId: number }, SessionSummary[]];
  session_prefill: [{ profileId: number; kind: SessionKind }, SessionSetup | null];
  session_start: [{ profileId: number; setup: SessionSetup }, LiveSession];
  session_live: [None, LiveSession | null];
  session_end: [None, SessionSummary | null];
  card_dismiss: [None, null];
  settings_get: [None, Settings];
  settings_save: [{ settings: Settings }, Settings];
  key_replace: [{ key: string }, KeyCheck];
  prepare_start: [{ profileId: number; setup: SessionSetup }, PrepareProgress];
  prepare_stop: [{ key: string }, null];
  ask: [{ text: string }, null];
  answer_painted: [{ card: number; rev: number }, null];
  bar_set_height: [{ height: number }, null];
}

/** Event name → payload. Must match app/src/ipc.rs `events`. */
export interface Events {
  'bar://state': BarStatus;
  'typing://ended': TypingEnded;
  'key://checked': KeyCheck;
  'session://started': LiveSession;
  'session://ended': SessionSummary | null;
  'answer://card': CardUpdate;
  'prepare://progress': PrepareProgress;
}

export function invoke<C extends keyof Commands>(
  cmd: C,
  ...args: Commands[C][0] extends None ? [] : [Commands[C][0]]
): Promise<Commands[C][1]> {
  return tauriInvoke<Commands[C][1]>(cmd, args[0] as Record<string, unknown> | undefined);
}

export function listen<E extends keyof Events>(event: E, handler: (payload: Events[E]) => void): Promise<UnlistenFn> {
  return tauriListen<Events[E]>(event, (e) => handler(e.payload));
}

/** A command's error as one sentence (commands reject with a plain string). */
export function errorText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
