// Words the screens show for the core's values (product copy from the design).
import type { DocKind, KeyCheck, Scenario, SessionKind, SessionSummary } from '../ipc';

export const KIND_LABEL: Record<SessionKind, string> = {
  interview: 'Interview · Live',
  mock: 'Interview · Mock practice',
  coding: 'Interview · Live coding',
  meeting: 'Meeting',
  assessment: 'Online assessment',
};

/** What the sheet's Start button says. */
export const START_LABEL: Record<SessionKind, string> = {
  interview: 'Start interview',
  mock: 'Start practice',
  coding: 'Start live coding',
  meeting: 'Start meeting',
  assessment: 'Start assessment',
};

/** The picker, in the design's order and groups. */
export const KIND_OPTIONS: { value: SessionKind; label: string; group: string; disabled?: boolean; hint?: string }[] = [
  { value: 'interview', label: 'Live', group: 'Interview' },
  { value: 'mock', label: 'Mock practice', group: 'Interview', disabled: true, hint: 'Coming later' },
  { value: 'coding', label: 'Live coding', group: 'Interview' },
  { value: 'meeting', label: 'Meeting', group: 'Other' },
  { value: 'assessment', label: 'Online assessment', group: 'Other' },
];

/** Scenario names, in the sheet's order. Their one-line descriptions are
 *  prompt copy and come from the core (`options().scenarios`). */
export const SCENARIOS: { value: Scenario; label: string }[] = [
  { value: 'general', label: 'General' },
  { value: 'software_engineering', label: 'Software engineering' },
  { value: 'system_design', label: 'System design' },
  { value: 'product_manager', label: 'Product or project manager' },
  { value: 'consultant', label: 'Consultant' },
  { value: 'cyber_security', label: 'Cyber security' },
  { value: 'data_science', label: 'Data science' },
  { value: 'cloud_engineering', label: 'Cloud engineering' },
];

/** The setup sheet's prepared-answers line. */
export function preparedLine(p: { ready: number; planned: number; status: string } | null, kind: string): string {
  if (kind === 'assessment') return 'You can start now.';
  if (!p) return 'Preparing answers to likely questions… You can start now.';
  switch (p.status) {
    case 'no_key':
      return 'Add your OpenAI key in Settings to prepare answers to likely questions. You can start now.';
    case 'ready':
      return p.planned > 0 ? `${p.planned} answers to likely questions are ready. You can start now.` : 'You can start now.';
    case 'failed':
      return 'Couldn’t prepare answers right now; questions will be answered live. You can start now.';
    case 'partial':
      return `${p.ready} of ${p.planned} likely answers are ready; the rest will be answered live. You can start now.`;
    default:
      return `Preparing answers to likely questions from your documents and this role: ${p.ready} of ${p.planned} ready. You can start now.`;
  }
}

export const DOC_TAG: Record<DocKind, string> = { pdf: 'PDF', docx: 'DOCX', txt: 'TXT' };

export function describeCheck(c: KeyCheck): string {
  switch (c.kind) {
    case 'valid':
      return `Key works (${c.models} models available).`;
    case 'invalid':
      return 'OpenAI rejected this key. Check that you copied all of it, and that it hasn’t been revoked.';
    case 'unreachable':
      return `Couldn’t reach OpenAI (${c.reason}). Check your internet connection.`;
    case 'unexpected':
      return `OpenAI answered with an error (HTTP ${c.status}). Try again in a minute.`;
  }
}

/** "yesterday", "Nov 26", "today"; plus duration when the session ended. */
export function whenLabel(s: SessionSummary, now = Date.now()): string {
  const d = new Date(s.started_at * 1000);
  const days = Math.floor((startOfDay(now) - startOfDay(d.getTime())) / 86_400_000);
  const when =
    days <= 0 ? 'today' : days === 1 ? 'yesterday' : d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
  const parts = [s.label, when];
  if (s.ended_at) parts.push(`${Math.max(1, Math.round((s.ended_at - s.started_at) / 60))} min`);
  return parts.join(' · ');
}

function startOfDay(t: number): number {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}
