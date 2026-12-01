// The setup sheet's Audio rows. M2 draws them as PLACEHOLDERS: no capture, no
// levels. M3 (audio and speech in the app) fills this seam — give it real
// sources and live levels through `AudioState`; nothing else on the sheet
// needs to change.
export interface AudioSource {
  /** Who it is: "Interviewer" (system audio) or "You" (microphone). */
  who: string;
  /** The device, e.g. "Call audio · Speakers (Realtek)". Null until M3. */
  device: string | null;
  /** 0–1, or null when there is no live level yet. */
  level: number | null;
}

export interface AudioState {
  /** "Both working", or why not. Null until M3. */
  status: string | null;
  sources: AudioSource[];
}

/** What M2 shows: the two rows the design has, without devices or levels. */
export function placeholderAudio(kind: 'interview' | 'coding' | 'meeting'): AudioState {
  const them = kind === 'meeting' ? 'Others' : 'Interviewer';
  return {
    status: null,
    sources: [
      { who: them, device: null, level: null },
      { who: 'You', device: null, level: null },
    ],
  };
}

export function AudioCard({ state, step }: { state: AudioState; step: number }) {
  return (
    <section aria-label="Audio" className="card" style={{ padding: 22 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        <StepBadge n={step} />
        <h2 style={{ fontSize: 17 }}>Audio</h2>
        <span style={{ flex: 1 }} />
        <span style={{ fontSize: 12, fontWeight: 600, color: state.status ? 'var(--ok)' : 'var(--faint)' }}>{state.status ?? 'Coming in the next update'}</span>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '130px minmax(0, 1fr) 160px', gap: '10px 14px', alignItems: 'center', fontSize: 14 }}>
        {state.sources.map((s) => (
          <div key={s.who} style={{ display: 'contents' }}>
            <span style={{ color: 'var(--muted)' }}>{s.who}</span>
            <span style={{ color: s.device ? 'var(--text)' : 'var(--faint)' }}>{s.device ?? (s.who === 'You' ? 'Microphone' : 'Call audio')}</span>
            <span aria-label={`${s.who} level`} role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={s.level == null ? undefined : Math.round(s.level * 100)} style={{ height: 8, borderRadius: 4, background: 'var(--field-line)', display: 'flex', opacity: s.level == null ? 0.5 : 1 }}>
              <span style={{ width: `${Math.round((s.level ?? 0) * 100)}%`, borderRadius: 4, background: 'var(--ok)' }} />
            </span>
          </div>
        ))}
      </div>
    </section>
  );
}

export function StepBadge({ n }: { n: number }) {
  return (
    <span aria-hidden="true" style={{ width: 26, height: 26, flex: 'none', borderRadius: 13, background: 'var(--accent-soft)', color: 'var(--accent-text)', fontSize: 13, fontWeight: 700, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
      {n}
    </span>
  );
}
