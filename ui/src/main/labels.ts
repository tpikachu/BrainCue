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

export const SCENARIOS: { value: Scenario; label: string; about: string }[] = [
  { value: 'general', label: 'General', about: 'Clear, honest answers for any role: the point first, then one example from your experience.' },
  { value: 'software_engineering', label: 'Software engineering', about: 'Answers lead with the decision and its trade-off, name concrete tech, and add a short code sketch when asked.' },
  { value: 'system_design', label: 'System design', about: 'Requirements first, then components, data flow and scaling, with the trade-offs named.' },
  { value: 'product_manager', label: 'Product or project manager', about: 'User problem, the metric that moves, and how you would prioritise and ship.' },
  { value: 'consultant', label: 'Consultant', about: 'Structured: the framework, the key numbers, and a recommendation you can defend.' },
  { value: 'cyber_security', label: 'Cyber security', about: 'Threats, controls and detection, with the standard you would follow.' },
  { value: 'data_science', label: 'Data science', about: 'The question, the data, the method and how you would validate it.' },
  { value: 'cloud_engineering', label: 'Cloud engineering', about: 'Services, reliability, cost and security, with the setup you would run.' },
];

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
