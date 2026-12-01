// 3 · The setup sheet (design: Setup.dc.html), one per session type, filled
// in from the profile's last session of that type. Start stores the session
// and shows the live bar.
import { useEffect, useRef, useState } from 'react';
import { errorText, invoke, listen, type Document, type LiveSession, type Options, type PrepareProgress, type Profile, type SessionKind, type SessionSetup } from '../ipc';
import { useDropTarget } from './App';
import { AudioCard, placeholderAudio, StepBadge } from './Audio';
import { browse } from './files';
import { addFiles } from './Home';
import { KIND_LABEL, preparedLine, SCENARIOS, START_LABEL } from './labels';
import { Select, Toast } from './ui';

export const JD_MAX = 8000;
/** Inputs must be still this long before a prepared set is (re)started. */
export const PREPARE_DEBOUNCE_MS = 1500;

export interface SetupProps {
  profile: Profile;
  kind: SessionKind;
  live: LiveSession | null;
  onBack: () => void;
  onStarted: (l: LiveSession) => void;
  onDocsChanged: () => Promise<unknown>;
}

export function Setup({ profile, kind, live, onBack, onStarted, onDocsChanged }: SetupProps) {
  const [setup, setSetup] = useState<SessionSetup | null>(null);
  const [docs, setDocs] = useState<Document[]>([]);
  const [options, setOptions] = useState<Options | null>(null);
  const [busy, setBusy] = useState(false);
  const [messages, setMessages] = useState<string[]>([]);
  const [reading, setReading] = useState(false);
  const [progress, setProgress] = useState<PrepareProgress | null>(null);
  const keyRef = useRef<string | null>(null);
  const started = useRef(false);

  // Prepared answers: (re)start once the sheet's inputs have been still for a
  // moment; the core reuses an unchanged set, and never starts without a key.
  useEffect(() => {
    if (!setup || live || setup.kind === 'assessment') return;
    const t = window.setTimeout(() => {
      invoke('prepare_start', { profileId: profile.id, setup })
        .then((p) => {
          keyRef.current = p.key || null;
          setProgress(p);
        })
        .catch(() => {});
    }, PREPARE_DEBOUNCE_MS);
    return () => window.clearTimeout(t);
  }, [setup, profile.id, live]);

  useEffect(() => {
    const un = listen('prepare://progress', (p) => {
      if (p.key === keyRef.current) setProgress(p);
    });
    return () => {
      un.then((f) => f());
      // Left without starting: stop generating (the set is kept).
      if (!started.current && keyRef.current) invoke('prepare_stop', { key: keyRef.current }).catch(() => {});
    };
  }, []);

  useEffect(() => {
    Promise.all([invoke('session_prefill', { profileId: profile.id, kind }), invoke('docs_list', { profileId: profile.id }), invoke('options')])
      .then(([s, d, o]) => {
        setSetup(s);
        setDocs(d);
        setOptions(o);
      })
      .catch((e) => setMessages([errorText(e)]));
  }, [profile.id, kind]);

  const patch = (p: Partial<Record<string, unknown>>) => setSetup((s) => (s ? ({ ...s, ...p } as SessionSetup) : s));
  const chosen = setup && 'documents' in setup ? setup.documents : [];
  const toggleDoc = (id: number) => patch({ documents: chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id] });

  async function addAndTick(paths: string[]) {
    if (!paths.length) return;
    setReading(true);
    try {
      const { added, failed } = await addFiles(profile.id, paths);
      setMessages(failed);
      setDocs(await invoke('docs_list', { profileId: profile.id }));
      setSetup((s) => (s && 'documents' in s ? ({ ...s, documents: [...s.documents, ...added.map((d) => d.id)] } as SessionSetup) : s));
      await onDocsChanged();
    } catch (e) {
      setMessages([errorText(e)]);
    } finally {
      setReading(false);
    }
  }

  async function jdFromFile(path: string) {
    setReading(true);
    try {
      const r = await invoke('file_text', { path });
      if (r.text != null) patch({ job_description: r.text });
      else if (r.error) setMessages([r.error]);
    } finally {
      setReading(false);
    }
  }

  useDropTarget((d) => {
    const el = document.elementFromPoint(d.x, d.y);
    const onJd = setup?.kind === 'interview' && el?.closest('[data-drop="jd"]');
    if (onJd && d.paths[0]) jdFromFile(d.paths[0]);
    else if (setup && 'documents' in setup) addAndTick(d.paths);
  });

  async function start() {
    if (!setup || busy) return;
    setBusy(true);
    try {
      const l = await invoke('session_start', { profileId: profile.id, setup });
      started.current = true;
      onStarted(l);
    } catch (e) {
      setMessages([errorText(e)]);
    } finally {
      setBusy(false);
    }
  }

  const docsCard = setup && 'documents' in setup && (
    <section aria-label="Documents" className="card" style={{ padding: 22 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        <StepBadge n={setup.kind === 'interview' ? 2 : 1} />
        <h2 style={{ fontSize: 17 }}>
          {setup.kind === 'interview' ? 'Documents for this interview' : setup.kind === 'meeting' ? 'Documents for this meeting' : 'Documents (optional)'}
        </h2>
      </div>
      {docs.length === 0 && <span className="note">This profile has no documents yet.</span>}
      {docs.map((d) => (
        <label key={d.id} className="row" style={{ padding: '10px 12px', cursor: 'pointer' }}>
          <input type="checkbox" checked={chosen.includes(d.id)} onChange={() => toggleDoc(d.id)} style={{ width: 18, height: 18, accentColor: 'var(--accent-ring)' }} />
          <span className="grow">{d.name}</span>
          <span className="note" style={{ color: chosen.includes(d.id) && d.is_resume ? 'var(--accent-text)' : undefined }}>{d.is_resume ? 'Default résumé' : ''}</span>
        </label>
      ))}
      <button type="button" className="btn dashed" style={{ height: 44 }} onClick={async () => addAndTick(await browse(true))} disabled={reading}>
        {reading ? 'Reading…' : 'Upload another file'}
      </button>
    </section>
  );

  const codingLanguages = (options?.coding_languages ?? ['Python']).map((l) => ({ value: l, label: l }));

  return (
    <>
      <div className="strip">
        <button type="button" className="crumb" onClick={onBack}>
          {profile.name}
        </button>
        <span className="sep">/</span>
        <span className="name">{KIND_LABEL[kind]}</span>
      </div>

      {!setup ? (
        <div style={{ flex: 1, padding: 32 }} className="note">
          {kind === 'mock' ? 'Mock practice comes later.' : 'Loading…'}
        </div>
      ) : (
        <div style={{ flex: 1, minHeight: 0, overflow: 'auto', display: 'grid', gridTemplateColumns: setup.kind === 'assessment' ? 'minmax(0, 560px)' : '560px minmax(0, 1fr)', gap: 20, padding: '24px 32px', alignContent: 'start' }}>
          {setup.kind === 'interview' && (
            <section aria-label="Interview" className="card" style={{ padding: 22, gap: 16 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <StepBadge n={1} />
                <h2 style={{ fontSize: 17 }}>Interview</h2>
                <span style={{ flex: 1 }} />
                <div role="group" aria-label="Setup mode" className="pill-group">
                  <button type="button" aria-pressed={setup.mode === 'quick'} onClick={() => patch({ mode: 'quick' })}>
                    Quick setup
                  </button>
                  <button type="button" aria-pressed={setup.mode === 'custom'} onClick={() => patch({ mode: 'custom' })}>
                    Custom prompt
                  </button>
                </div>
              </div>

              {setup.mode === 'quick' ? (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <Select label="Scenario" id="scenario" value={setup.scenario} onChange={(v) => patch({ scenario: v })} options={SCENARIOS.map((s) => ({ value: s.value, label: s.label }))} />
                  <span style={{ fontSize: 12, lineHeight: 1.5, color: 'var(--muted)' }}>{options?.scenarios.find((s) => s.id === setup.scenario)?.label}</span>
                </div>
              ) : (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <label htmlFor="prompt" className="label">
                    Custom prompt <span style={{ fontWeight: 400 }}>(how answers should sound)</span>
                  </label>
                  <textarea id="prompt" className="field" rows={4} maxLength={4000} value={setup.custom_prompt} onChange={(e) => patch({ custom_prompt: e.target.value })} placeholder="For example: answer as a staff engineer, short and direct, always with one metric." />
                </div>
              )}

              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 12 }}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <label htmlFor="company" className="label">Company</label>
                  <input id="company" className="field" maxLength={120} value={setup.company} onChange={(e) => patch({ company: e.target.value })} />
                </div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <label htmlFor="position" className="label">Position</label>
                  <input id="position" className="field" maxLength={120} value={setup.position} onChange={(e) => patch({ position: e.target.value })} />
                </div>
              </div>

              <div data-drop="jd" style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <label htmlFor="jd" className="label">
                  Job description <span style={{ fontWeight: 400 }}>(paste, or drop a file)</span>
                </label>
                <textarea id="jd" className="field" style={{ minHeight: 160 }} maxLength={JD_MAX} value={setup.job_description} onChange={(e) => patch({ job_description: e.target.value })} />
                <span style={{ fontSize: 12, color: 'var(--faint)', alignSelf: 'flex-end' }}>
                  {setup.job_description.length.toLocaleString('en-US')} / {JD_MAX.toLocaleString('en-US')}
                </span>
              </div>
            </section>
          )}

          {setup.kind === 'meeting' && (
            <section aria-label="Meeting" className="card" style={{ padding: 22, gap: 16, alignSelf: 'start' }}>
              <h2 style={{ fontSize: 17 }}>Meeting</h2>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <label htmlFor="title" className="label">
                  Title <span style={{ fontWeight: 400 }}>(optional)</span>
                </label>
                <input id="title" className="field" maxLength={120} value={setup.title} onChange={(e) => patch({ title: e.target.value })} placeholder="Weekly sync" />
              </div>
            </section>
          )}

          {(setup.kind === 'coding' || setup.kind === 'assessment') && (
            <section aria-label={setup.kind === 'coding' ? 'Live coding' : 'Online assessment'} className="card" style={{ padding: 22, gap: 16, alignSelf: 'start' }}>
              <h2 style={{ fontSize: 17 }}>{setup.kind === 'coding' ? 'Live coding' : 'Online assessment'}</h2>
              <Select label="Language" id="language" value={setup.language} onChange={(v) => patch({ language: v })} options={codingLanguages} />
              {setup.kind === 'assessment' && <span className="note">No audio in an assessment: you screenshot each question.</span>}
            </section>
          )}

          {setup.kind !== 'assessment' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 20, minWidth: 0 }}>
              {docsCard}
              <AudioCard state={placeholderAudio(setup.kind)} step={setup.kind === 'interview' ? 3 : 2} />
            </div>
          )}
        </div>
      )}

      <div style={{ height: 84, flex: 'none', padding: '0 32px', borderTop: '1px solid var(--line)', background: 'var(--chrome)', display: 'flex', alignItems: 'center', gap: 16 }}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--accent-text)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="M13 2L3 14h9l-1 8 10-12h-9l1-8z" />
        </svg>
        <span style={{ flex: 1, fontSize: 14, color: 'var(--text-2)' }} data-testid="prepared">
          {preparedLine(progress, setup?.kind ?? kind)}
        </span>
        <button type="button" className="btn primary tall" onClick={start} disabled={!setup || busy || live != null} title={live ? 'A session is already running' : undefined}>
          {START_LABEL[kind]}
        </button>
      </div>
      <Toast lines={messages} onClose={() => setMessages([])} />
    </>
  );
}
