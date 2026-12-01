// An in-memory stand-in for the Rust core, behind Tauri's IPC mock: the UI
// tests run every screen with no core, no provider and no network. It keeps
// just enough state (profiles, documents, sessions, settings, the key) to
// check that screens send the right commands and show what comes back.
import { mockIPC } from '@tauri-apps/api/mocks';
import type { Document, KeyCheck, LiveSession, Profile, SessionKind, SessionSetup, SessionSummary, Settings } from '../ipc';

export const DEFAULT_SETTINGS: Settings = {
  answer_model: 'gpt-6-luna',
  response_length: 'short',
  answer_structure: 'bullets',
  screenshot_replies: 'quality',
  speech: 'on_device',
  language: 'English',
  shortcuts: {
    toggle_bar: 'Ctrl+Shift+H',
    screenshot: 'Ctrl+Shift+U',
    recapture: 'F6',
    answer_now: 'Ctrl+Enter',
    click_through: 'Ctrl+Shift+X',
    keep_on_top: 'Ctrl+Shift+T',
    pause: 'Ctrl+Shift+P',
  },
};

/** The core's scenario descriptions (prompt copy v2), as options() sends them. */
export const SCENARIO_COPY = [
  { id: 'general', label: 'Clear, honest answers for any role: the point first, then one example from your own experience.' },
  { id: 'software_engineering', label: 'Answers lead with the decision and its trade-off, name concrete tech, and add a short code sketch when asked.' },
  { id: 'system_design', label: 'The design in one sentence, then requirements and scale, the components and data flow, and every trade-off named.' },
  { id: 'product_manager', label: "The user problem, the metric that moves, and how you'd prioritize, ship and learn, with an example you led." },
  { id: 'consultant', label: 'Structured and top-down. The answer first, a simple framework behind it, and the numbers that decide it.' },
  { id: 'cyber_security', label: "The threat, the control, and how you'd detect and respond, with the standards you'd follow." },
  { id: 'data_science', label: "The business goal behind the question, the data and method, and how you'd validate it and explain it." },
  { id: 'cloud_engineering', label: "Services and architecture, then reliability, cost and security, with the setup you'd actually run." },
];

export interface FakeOptions {
  /** prepare_start answers with this (default: generating, 0 of 30). */
  prepare?: { status: string; ready: number; planned: number };
  profiles?: string[];
  check?: KeyCheck;
  /** path → failure sentence (otherwise the file parses). */
  failing?: Record<string, string>;
  sessions?: { kind: SessionKind; setup: SessionSetup; title: string; ago?: number }[];
}

export function fakeCore(opts: FakeOptions = {}) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  let nextId = 1;
  const profiles: Profile[] = [];
  const docs: Document[] = [];
  const sessions: (SessionSummary & { profile: number; setup: SessionSetup })[] = [];
  let settings: Settings = structuredClone(DEFAULT_SETTINGS);
  let key: 'missing' | 'stored' = 'missing';
  let live: LiveSession | null = null;
  let cardSeen = false;
  let active: number | null = null;

  const mkProfile = (name: string): Profile => {
    const p: Profile = { id: nextId++, name, initials: name.split(/\s+/).map((w) => w[0]?.toUpperCase()).slice(0, 2).join(''), documents: 0, resume_doc_id: null };
    profiles.push(p);
    active ??= p.id;
    return p;
  };
  const count = () => profiles.forEach((p) => (p.documents = docs.filter((d) => d.profile_id === p.id).length));
  const stem = (path: string) => (path.split(/[\\/]/).pop() ?? path).replace(/\.[^.]+$/, '');
  const kindOf = (path: string): Document['kind'] => (path.toLowerCase().endsWith('.pdf') ? 'pdf' : path.toLowerCase().endsWith('.docx') ? 'docx' : 'txt');
  const addDoc = (profileId: number, path: string): Document => {
    const d: Document = { id: nextId++, profile_id: profileId, name: stem(path), kind: kindOf(path), bytes: 1000, chars: 500, truncated: false, is_resume: false };
    docs.push(d);
    count();
    return d;
  };

  for (const n of opts.profiles ?? []) mkProfile(n);
  if (profiles.length) key = 'stored';
  const now = Math.floor(Date.now() / 1000);
  for (const s of opts.sessions ?? []) {
    sessions.unshift({ id: nextId++, kind: s.kind, label: label(s.kind), title: s.title, started_at: now - (s.ago ?? 86_400), ended_at: now - (s.ago ?? 86_400) + 2460, profile: profiles[0].id, setup: s.setup });
  }

  mockIPC(
    (cmd, raw) => {
      const args = (raw ?? {}) as Record<string, any>;
      calls.push({ cmd, args });
      switch (cmd) {
        case 'app_info':
          return { version: '0.1.0', build: 'debug', heal_schedule: 'timer-period', theme: null };
        case 'boot':
          return { first_run: profiles.length === 0, profiles: structuredClone(profiles), active_profile: active, key, live };
        case 'options':
          return { models: [{ id: 'gpt-6-luna', label: 'GPT-6 Luna · Fast' }, { id: 'gpt-6.1-terra', label: 'GPT-6.1 Terra · Stronger' }], languages: ['English', 'German', 'French'], coding_languages: ['Python', 'Go', 'Java'], scenarios: SCENARIO_COPY };
        case 'first_run': {
          const check = opts.check ?? { kind: 'valid', models: 3 };
          if (!args.skipCheck && check.kind !== 'valid') return { kind: 'key_failed', check };
          key = 'stored';
          const p = mkProfile(String(args.name).trim());
          active = p.id;
          let resume_error: string | null = null;
          if (args.resume) {
            const fail = opts.failing?.[args.resume];
            if (fail) resume_error = fail;
            else {
              const d = addDoc(p.id, args.resume);
              p.resume_doc_id = d.id;
              d.is_resume = true;
            }
          }
          return { kind: 'done', profile: structuredClone(p), resume_error };
        }
        case 'profiles_list':
          count();
          return structuredClone(profiles);
        case 'profile_create': {
          if (!String(args.name).trim()) throw 'Enter a name.';
          const p = mkProfile(String(args.name).trim());
          active = p.id;
          return p;
        }
        case 'profile_rename': {
          const p = profiles.find((x) => x.id === args.id)!;
          p.name = String(args.name).trim();
          return p;
        }
        case 'profile_delete': {
          if (profiles.length <= 1) throw 'This is the only profile. Create another one before deleting it.';
          profiles.splice(profiles.findIndex((x) => x.id === args.id), 1);
          return structuredClone(profiles);
        }
        case 'profile_select':
          active = args.id;
          return profiles.find((x) => x.id === args.id);
        case 'docs_list':
          return structuredClone(docs.filter((d) => d.profile_id === args.profileId));
        case 'docs_add':
          return (args.paths as string[]).map((path) => {
            const file = path.split(/[\\/]/).pop()!;
            const fail = opts.failing?.[path];
            return fail ? { file, document: null, error: fail } : { file, document: addDoc(args.profileId, path), error: null };
          });
        case 'docs_rename': {
          const d = docs.find((x) => x.id === args.id)!;
          d.name = String(args.name);
          return d;
        }
        case 'docs_remove':
          docs.splice(docs.findIndex((x) => x.id === args.id), 1);
          count();
          return null;
        case 'file_text':
          return opts.failing?.[args.path] ? { text: null, error: opts.failing[args.path] } : { text: `Text of ${stem(args.path)}`, error: null };
        case 'sessions_recent':
          return structuredClone(sessions.filter((s) => s.profile === args.profileId).slice(0, 5));
        case 'session_prefill': {
          const last = sessions.find((s) => s.profile === args.profileId && s.kind === args.kind);
          if (last) return structuredClone(last.setup);
          const p = profiles.find((x) => x.id === args.profileId)!;
          const d = p.resume_doc_id ? [p.resume_doc_id] : [];
          switch (args.kind as SessionKind) {
            case 'interview':
              return { kind: 'interview', mode: 'quick', scenario: 'general', custom_prompt: '', company: '', position: '', job_description: '', documents: d };
            case 'coding':
              return { kind: 'coding', language: 'Python', documents: d };
            case 'meeting':
              return { kind: 'meeting', title: '', documents: [] };
            case 'assessment':
              return { kind: 'assessment', language: 'Python' };
            default:
              return null;
          }
        }
        case 'session_start': {
          if (live) throw 'A session is already running. End it first.';
          const setup = args.setup as SessionSetup;
          const title = setup.kind === 'interview' ? [setup.company, setup.position].filter(Boolean).join(' · ') || label(setup.kind) : label(setup.kind);
          const s = { id: nextId++, kind: setup.kind as SessionKind, label: label(setup.kind), title, started_at: Math.floor(Date.now() / 1000), ended_at: null, profile: args.profileId, setup };
          sessions.unshift(s);
          live = { id: s.id, kind: s.kind, label: s.label, title, started_at: s.started_at, show_card: !cardSeen, shortcuts: [] };
          return live;
        }
        case 'session_live':
          return live;
        case 'session_end': {
          const l = live;
          live = null;
          const ended = l ? sessions.find((s) => s.id === l.id) : undefined;
          if (ended) ended.ended_at = ended.started_at + 125;
          return ended ?? null;
        }
        case 'card_dismiss':
          cardSeen = true;
          return null;
        case 'settings_get':
          return structuredClone(settings);
        case 'settings_save': {
          const s = args.settings as Settings;
          const all = Object.values(s.shortcuts);
          if (new Set(all).size !== all.length) throw `${all.find((v, i) => all.indexOf(v) !== i)} is used twice.`;
          settings = structuredClone(s);
          return structuredClone(settings);
        }
        case 'key_state':
          return key;
        case 'key_replace': {
          const check = opts.check ?? { kind: 'valid', models: 3 };
          if (check.kind === 'valid') key = 'stored';
          return check;
        }
        case 'key_check':
          return opts.check ?? { kind: 'valid', models: 3 };
        case 'key_clear':
          key = 'missing';
          return key;
        case 'typing_begin':
          return { on: true, focus_ok: true, ms: 2 };
        case 'typing_end':
          return { on: false, focus_ok: true, ms: 2 };
        case 'prepare_start':
          return { key: 'set-' + JSON.stringify(args.setup).length, ready: 0, planned: 30, status: 'generating', ...(opts.prepare ?? {}) };
        case 'prepare_stop':
        case 'ask':
        case 'answer_painted':
        case 'bar_set_height':
          return null;
        case 'plugin:dialog|open':
          return null;
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );

  return {
    calls,
    names: () => calls.map((c) => c.cmd),
    last: (cmd: string) => [...calls].reverse().find((c) => c.cmd === cmd)?.args,
    state: { profiles, docs, sessions, get settings() { return settings; }, get key() { return key; }, get live() { return live; } },
  };
}

function label(k: SessionKind): string {
  return { interview: 'Interview · Live', mock: 'Interview · Mock practice', coding: 'Interview · Live coding', meeting: 'Meeting', assessment: 'Online assessment' }[k];
}
