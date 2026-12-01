// 2 · Home (design: Home.dc.html): profiles on the left; the Start card with
// the session-type picker; the profile's documents (drop anywhere, or Add);
// recent sessions.
import { useCallback, useEffect, useState } from 'react';
import { errorText, invoke, type Document, type LiveSession, type Profile, type SessionKind, type SessionSummary } from '../ipc';
import { useDropTarget } from './App';
import { browse } from './files';
import { DOC_TAG, KIND_LABEL, KIND_OPTIONS, whenLabel } from './labels';
import { Confirm, Logo, Select, Toast } from './ui';

export interface HomeProps {
  profiles: Profile[];
  active: Profile;
  live: LiveSession | null;
  onSelect: (id: number) => Promise<void>;
  onProfilesChanged: () => Promise<Profile[]>;
  onActiveChanged: (id: number) => void;
  onContinue: (kind: SessionKind) => void;
  onSettings: () => void;
  onEnd: () => Promise<void>;
}

/** Add files to a profile; returns one sentence per file that failed. */
export async function addFiles(profileId: number, paths: string[]): Promise<{ added: Document[]; failed: string[] }> {
  if (paths.length === 0) return { added: [], failed: [] };
  const results = await invoke('docs_add', { profileId, paths });
  return {
    added: results.flatMap((r) => (r.document ? [r.document] : [])),
    failed: results.flatMap((r) => (r.error ? [r.error] : [])),
  };
}

export function Home(props: HomeProps) {
  const { profiles, active, live } = props;
  const [docs, setDocs] = useState<Document[]>([]);
  const [recent, setRecent] = useState<SessionSummary[]>([]);
  const [kind, setKind] = useState<SessionKind>('interview');
  const [reading, setReading] = useState(0);
  const [messages, setMessages] = useState<string[]>([]);
  const [renamingDoc, setRenamingDoc] = useState<number | null>(null);
  const [profileEdit, setProfileEdit] = useState<{ id: number | null; name: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<Profile | null>(null);

  const load = useCallback(async () => {
    const [d, r] = await Promise.all([invoke('docs_list', { profileId: active.id }), invoke('sessions_recent', { profileId: active.id })]);
    setDocs(d);
    setRecent(r);
    // The picker starts on the last session's type (Mock has no sheet yet).
    if (r[0] && r[0].kind !== 'mock') setKind(r[0].kind);
    else setKind('interview');
  }, [active.id]);

  // Reload when the profile changes, and when a session starts or ends (the
  // recent list and the "Last:" line follow it).
  const liveId = live?.id ?? null;
  useEffect(() => {
    load().catch((e) => setMessages([errorText(e)]));
  }, [load, liveId]);

  async function add(paths: string[]) {
    if (paths.length === 0) return;
    setReading((n) => n + paths.length);
    try {
      const { failed } = await addFiles(active.id, paths);
      setMessages(failed);
      await load();
      await props.onProfilesChanged();
    } catch (e) {
      setMessages([errorText(e)]);
    } finally {
      setReading((n) => n - paths.length);
    }
  }
  useDropTarget((d) => add(d.paths));

  async function saveProfile() {
    if (!profileEdit) return;
    try {
      if (profileEdit.id == null) {
        const p = await invoke('profile_create', { name: profileEdit.name });
        await props.onProfilesChanged();
        props.onActiveChanged(p.id);
      } else {
        await invoke('profile_rename', { id: profileEdit.id, name: profileEdit.name });
        await props.onProfilesChanged();
      }
      setProfileEdit(null);
    } catch (e) {
      setMessages([errorText(e)]);
    }
  }

  async function deleteProfile(p: Profile) {
    setConfirmDelete(null);
    try {
      const rest = await invoke('profile_delete', { id: p.id });
      await props.onProfilesChanged();
      if (rest[0]) await props.onSelect(rest[0].id);
    } catch (e) {
      setMessages([errorText(e)]);
    }
  }

  const last = recent[0];
  return (
    <>
      <div className="strip">
        <Logo />
        <span className="name">BrainCue</span>
        <span style={{ flex: 1 }} />
        <button type="button" aria-label="Settings" className="icon-button" onClick={props.onSettings}>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
          </svg>
        </button>
      </div>

      <div style={{ flex: 1, display: 'flex', minHeight: 0 }}>
        <nav aria-label="Profiles" style={{ width: 240, flex: 'none', padding: '20px 14px', borderRight: '1px solid var(--line)', background: 'var(--chrome)', display: 'flex', flexDirection: 'column', gap: 6, overflow: 'auto' }}>
          <span style={{ fontSize: 11, fontWeight: 600, letterSpacing: 0.8, color: 'var(--faint)', padding: '0 10px 6px' }}>PROFILES</span>
          {profiles.map((p) =>
            profileEdit?.id === p.id ? (
              <ProfileNameInput key={p.id} value={profileEdit.name} label={`Rename ${p.name}`} onChange={(name) => setProfileEdit({ id: p.id, name })} onSave={saveProfile} onCancel={() => setProfileEdit(null)} />
            ) : (
              <div key={p.id} style={{ position: 'relative' }}>
                <button
                  type="button"
                  aria-current={p.id === active.id ? 'true' : undefined}
                  onClick={() => props.onSelect(p.id)}
                  style={{ width: '100%', display: 'flex', alignItems: 'center', gap: 10, padding: 10, borderRadius: 10, border: 0, textAlign: 'left', background: p.id === active.id ? 'var(--field)' : 'transparent', color: p.id === active.id ? 'var(--text)' : 'var(--text-2)' }}
                >
                  <span style={{ width: 30, height: 30, flex: 'none', borderRadius: 15, background: p.id === active.id ? 'var(--accent)' : 'var(--field-line)', color: p.id === active.id ? 'var(--on-accent)' : 'var(--text)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 12, fontWeight: 700 }}>{p.initials}</span>
                  <span style={{ display: 'flex', flexDirection: 'column', minWidth: 0 }}>
                    <span style={{ fontSize: 14, fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{p.name}</span>
                    <span style={{ fontSize: 12, color: 'var(--muted)' }}>{p.documents === 1 ? '1 document' : `${p.documents} documents`}</span>
                  </span>
                </button>
                {p.id === active.id && (
                  <span style={{ position: 'absolute', right: 6, top: 12, display: 'flex', gap: 2 }}>
                    <button type="button" className="icon-button" style={{ width: 26, height: 26 }} aria-label={`Rename ${p.name}`} onClick={() => setProfileEdit({ id: p.id, name: p.name })}>
                      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4z" /></svg>
                    </button>
                    {profiles.length > 1 && (
                      <button type="button" className="icon-button" style={{ width: 26, height: 26 }} aria-label={`Delete ${p.name}`} onClick={() => setConfirmDelete(p)}>
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
                      </button>
                    )}
                  </span>
                )}
              </div>
            ),
          )}
          {profileEdit?.id === null ? (
            <ProfileNameInput value={profileEdit.name} label="New profile name" onChange={(name) => setProfileEdit({ id: null, name })} onSave={saveProfile} onCancel={() => setProfileEdit(null)} />
          ) : (
            <button type="button" onClick={() => setProfileEdit({ id: null, name: '' })} style={{ marginTop: 4, display: 'flex', alignItems: 'center', gap: 10, padding: 10, borderRadius: 10, border: '1px dashed var(--field-line)', background: 'transparent', color: 'var(--accent-text)', fontSize: 14, fontWeight: 600 }}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
              New profile
            </button>
          )}
        </nav>

        <main style={{ flex: 1, minWidth: 0, padding: '28px 36px', display: 'flex', flexDirection: 'column', gap: 24, overflow: 'auto' }}>
          {live && (
            <div className="banner" role="status">
              <span style={{ width: 9, height: 9, borderRadius: 5, background: 'var(--ok)', flex: 'none' }} />
              <span style={{ flex: 1 }}>
                <strong>{live.label}</strong> is running. The live bar is at the top of your screen.
              </span>
              <button type="button" className="btn small danger" onClick={() => props.onEnd()}>
                End session
              </button>
            </div>
          )}
          <section aria-label="Start a session" className="card" style={{ padding: 24, gap: 16 }}>
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 12 }}>
              <h1 style={{ margin: 0, fontSize: 22, fontWeight: 700 }}>Start a session</h1>
              {last && (
                <span style={{ fontSize: 13, color: 'var(--muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                  Last: {last.label}
                  {last.title && last.title !== last.label ? ` · ${last.title.replace(' · ', ', ')}` : ''}
                </span>
              )}
            </div>
            <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
              <div style={{ width: 320, flex: 'none' }}>
                <Select label="Session type" value={kind} onChange={setKind} options={KIND_OPTIONS} display={KIND_LABEL[kind]} id="type" />
              </div>
              <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0 }}>
                <span className="label" style={{ marginBottom: 6 }}>What happens next</span>
                <p style={{ margin: 0, minHeight: 44, display: 'flex', alignItems: 'center', fontSize: 14, color: 'var(--text-2)' }}>
                  {kind === 'assessment' ? 'One setup sheet, filled in from last time: the language.' : 'One setup sheet, filled in from last time: role, documents, audio.'}
                </p>
              </div>
              <button type="button" className="btn primary" style={{ marginTop: 22 }} onClick={() => props.onContinue(kind)} disabled={live != null} title={live ? 'End the running session first' : undefined}>
                Continue
              </button>
            </div>
            <span className="visually-hidden" aria-live="polite">
              {KIND_LABEL[kind]}
            </span>
          </section>

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 20 }}>
            <section aria-label="Documents" className="card">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                <h2>Documents</h2>
                <button type="button" className="btn small" onClick={async () => add(await browse(true))}>
                  Add
                </button>
              </div>
              {docs.length === 0 && reading === 0 && <span className="note">No documents yet. Add your résumé, notes or a job description.</span>}
              {docs.map((d) => (
                <div key={d.id} className="row">
                  <span className="tag">{DOC_TAG[d.kind]}</span>
                  {renamingDoc === d.id ? (
                    <DocNameInput doc={d} onDone={async (name) => {
                      setRenamingDoc(null);
                      if (name && name !== d.name) {
                        try {
                          await invoke('docs_rename', { id: d.id, name });
                          await load();
                        } catch (e) {
                          setMessages([errorText(e)]);
                        }
                      }
                    }} />
                  ) : (
                    <span className="grow">{d.name}</span>
                  )}
                  <span className="note" style={{ whiteSpace: 'nowrap' }}>{d.is_resume ? 'Default résumé' : d.truncated ? 'Shortened to fit' : ''}</span>
                  <button type="button" className="icon-button" style={{ width: 26, height: 26 }} aria-label={`Rename ${d.name}`} onClick={() => setRenamingDoc(d.id)}>
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4z" /></svg>
                  </button>
                  <button type="button" className="icon-button" style={{ width: 26, height: 26 }} aria-label={`Remove ${d.name}`} onClick={async () => {
                    try {
                      await invoke('docs_remove', { id: d.id });
                      await load();
                      await props.onProfilesChanged();
                    } catch (e) {
                      setMessages([errorText(e)]);
                    }
                  }}>
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
                  </button>
                </div>
              ))}
              {reading > 0 && <span className="note" role="status">Reading {reading === 1 ? '1 file' : `${reading} files`}…</span>}
              <span className="note faint">Drop files anywhere on this window to add them.</span>
            </section>

            <section aria-label="Recent sessions" className="card">
              <h2>Recent sessions</h2>
              {recent.length === 0 && <span className="note">No sessions yet. They’ll show here, ready to pick up.</span>}
              {recent.map((s) => (
                <div key={s.id} className="row">
                  <span style={{ flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0 }}>
                    <span style={{ fontSize: 14, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{s.title}</span>
                    <span className="note">{whenLabel(s)}</span>
                  </span>
                  <button type="button" className="btn small" disabled title="Resume comes in a later update">
                    Resume
                  </button>
                </div>
              ))}
            </section>
          </div>
        </main>
      </div>
      <Toast lines={messages} onClose={() => setMessages([])} />
      {confirmDelete && (
        <Confirm
          title={`Delete ${confirmDelete.name}?`}
          body={`Its ${confirmDelete.documents === 1 ? 'document' : `${confirmDelete.documents} documents`} and sessions are deleted from this computer too. This can’t be undone.`}
          confirm="Delete profile"
          onConfirm={() => deleteProfile(confirmDelete)}
          onCancel={() => setConfirmDelete(null)}
        />
      )}
    </>
  );
}

function ProfileNameInput(props: { value: string; label: string; onChange: (v: string) => void; onSave: () => void; onCancel: () => void }) {
  return (
    <input
      className="field"
      aria-label={props.label}
      autoFocus
      value={props.value}
      maxLength={80}
      onChange={(e) => props.onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') props.onSave();
        if (e.key === 'Escape') props.onCancel();
      }}
      onBlur={() => (props.value.trim() ? props.onSave() : props.onCancel())}
    />
  );
}

function DocNameInput({ doc, onDone }: { doc: Document; onDone: (name: string | null) => void }) {
  const [v, setV] = useState(doc.name);
  return (
    <input
      className="field"
      style={{ height: 30, flex: 1 }}
      aria-label={`New name for ${doc.name}`}
      autoFocus
      value={v}
      maxLength={120}
      onChange={(e) => setV(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') onDone(v.trim() || null);
        if (e.key === 'Escape') onDone(null);
      }}
      onBlur={() => onDone(v.trim() || null)}
    />
  );
}
