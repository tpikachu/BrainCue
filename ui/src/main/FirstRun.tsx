// 1 · First run, on one screen (design: Main.dc.html): name, résumé
// (optional), key. The key is checked when the user continues; a failed check
// says why and keeps everything typed.
import { useState, type FormEvent } from 'react';
import { errorText, invoke, type KeyCheck, type Profile } from '../ipc';
import { useDropTarget } from './App';
import { browse, fileName } from './files';
import { describeCheck } from './labels';
import { Logo } from './ui';

const RESUME_TYPES = /\.(pdf|docx|txt)$/i;

export function FirstRun({ onDone }: { onDone: (p: Profile) => void }) {
  const [name, setName] = useState('');
  const [key, setKey] = useState('');
  const [resume, setResume] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [failed, setFailed] = useState<KeyCheck | null>(null);
  const [resumeError, setResumeError] = useState<{ text: string; profile: Profile } | null>(null);

  function pick(paths: string[]) {
    const p = paths.find((x) => RESUME_TYPES.test(x));
    if (p) {
      setResume(p);
      setProblem(null);
    } else if (paths.length) {
      setProblem(`${fileName(paths[0])} isn’t a PDF, DOCX or TXT file.`);
    }
  }
  useDropTarget((d) => pick(d.paths));

  async function submit(e: FormEvent, skipCheck = false) {
    e.preventDefault();
    if (busy) return;
    if (!name.trim()) return setProblem('Enter your name.');
    if (!key.trim()) return setProblem('Paste your OpenAI API key.');
    setBusy(true);
    setProblem(null);
    setFailed(null);
    try {
      const r = await invoke('first_run', { name, key, resume, skipCheck });
      if (r.kind === 'key_failed') {
        setFailed(r.check);
      } else {
        setKey('');
        if (r.resume_error) setResumeError({ text: r.resume_error, profile: r.profile });
        else onDone(r.profile);
      }
    } catch (err) {
      setProblem(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <div className="strip">
        <Logo />
        <span className="name">BrainCue</span>
      </div>
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', overflow: 'auto', padding: 24 }}>
        <form onSubmit={submit} style={{ width: 480, display: 'flex', flexDirection: 'column', gap: 22 }} noValidate>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <h1 style={{ margin: 0, fontSize: 28, fontWeight: 700, letterSpacing: -0.4 }}>Set up BrainCue</h1>
            <p style={{ margin: 0, fontSize: 15, lineHeight: 1.5, color: 'var(--muted)' }}>
              One screen, then you’re ready to start. Everything stays on this computer, except what an answer sends to your AI provider.
            </p>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <label htmlFor="name" style={{ fontSize: 13, fontWeight: 600 }}>
              Your name
            </label>
            <input id="name" className="field big" autoFocus autoComplete="name" value={name} onChange={(e) => setName(e.target.value)} />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <span style={{ fontSize: 13, fontWeight: 600 }}>
              Résumé <span style={{ fontWeight: 400, color: 'var(--muted)' }}>(optional — you can add it at Start)</span>
            </span>
            <button
              type="button"
              aria-label={resume ? `Résumé: ${fileName(resume)}. Choose another` : 'Add a résumé'}
              onClick={async () => pick(await browse(false))}
              style={{ height: 96, borderRadius: 12, border: '1.5px dashed var(--field-line)', background: 'var(--field)', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 12 }}
            >
              <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="var(--accent-text)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M12 16V4M7 9l5-5 5 5" />
                <path d="M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3" />
              </svg>
              {resume ? (
                <span style={{ fontSize: 14, color: 'var(--text-2)' }}>
                  {fileName(resume)} · <span className="link" style={{ fontWeight: 600 }}>change</span>
                </span>
              ) : (
                <span style={{ fontSize: 14, color: 'var(--text-2)' }}>
                  Drop a PDF or DOCX, or <span className="link" style={{ fontWeight: 600 }}>browse</span>
                </span>
              )}
            </button>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <label htmlFor="key" style={{ fontSize: 13, fontWeight: 600 }}>
              OpenAI API key
            </label>
            <input id="key" className="field big" type="password" autoComplete="off" spellCheck={false} placeholder="sk-…" value={key} onChange={(e) => setKey(e.target.value)} />
            <span style={{ fontSize: 12, color: 'var(--muted)' }}>Encrypted on this computer. Checked when you continue.</span>
          </div>

          {failed && (
            <div role="alert" className="error">
              {describeCheck(failed)}
              {failed.kind === 'unreachable' && (
                <div style={{ marginTop: 8 }}>
                  <button type="button" className="btn small" onClick={(e) => submit(e, true)} disabled={busy}>
                    Continue without checking
                  </button>
                </div>
              )}
            </div>
          )}
          {problem && (
            <div role="alert" className="error">
              {problem}
            </div>
          )}
          {resumeError ? (
            <div role="alert" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <span className="error">{resumeError.text} You’re set up anyway — add it from Home.</span>
              <button type="button" className="btn primary tall" onClick={() => onDone(resumeError.profile)}>
                Continue
              </button>
            </div>
          ) : (
            <button type="submit" className="btn primary tall" disabled={busy}>
              {busy ? 'Checking your key…' : 'Continue'}
            </button>
          )}
        </form>
      </div>
    </>
  );
}
