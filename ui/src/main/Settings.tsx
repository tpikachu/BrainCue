// Settings, on one page (design: Settings.dc.html). Every change is saved at
// once and read back from the core; shortcuts are shown, edited and saved
// here, and registered globally in M6.
import { useEffect, useState, type ReactNode } from 'react';
import { errorText, invoke, type KeyCheck, type KeyState, type Options, type Settings as S, type Shortcuts } from '../ipc';
import { describeCheck } from './labels';
import { Segmented, Select } from './ui';

const KEY_STATE: Record<KeyState, string> = {
  missing: 'No key stored.',
  stored: 'A key is stored, encrypted for this Windows user.',
  unreadable: 'A key is stored but can’t be read on this PC — enter it again.',
};

export const SHORTCUT_ROWS: { key: keyof Shortcuts; label: string }[] = [
  { key: 'toggle_bar', label: 'Hide or show BrainCue' },
  { key: 'screenshot', label: 'Screenshot an area' },
  { key: 'recapture', label: 'Screenshot the same area again' },
  { key: 'answer_now', label: 'Answer what was just said, now' },
  { key: 'click_through', label: 'Click-through' },
  { key: 'keep_on_top', label: 'Keep on top' },
  { key: 'pause', label: 'Pause' },
];

/** A key press as a shortcut ("Ctrl+Shift+H"), or null for a lone modifier. */
export function comboFrom(e: { key: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): string | null {
  if (['Control', 'Shift', 'Alt', 'Meta', 'OS'].includes(e.key)) return null;
  const key = e.key === ' ' ? 'Space' : e.key === 'Escape' ? 'Esc' : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', key].filter(Boolean).join('+');
}

function Row({ title, about, children }: { title: string; about: string; children: ReactNode }) {
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) 380px', gap: 20, alignItems: 'center', padding: '16px 0', borderBottom: '1px solid var(--line)' }}>
      <div>
        <div style={{ fontSize: 15, fontWeight: 600 }}>{title}</div>
        <div style={{ fontSize: 13, color: 'var(--muted)', lineHeight: 1.5 }}>{about}</div>
      </div>
      <div>{children}</div>
    </div>
  );
}

export function Settings({ onClose }: { onClose: () => void }) {
  const [s, setS] = useState<S | null>(null);
  const [options, setOptions] = useState<Options | null>(null);
  const [keyState, setKeyState] = useState<KeyState | null>(null);
  const [key, setKey] = useState('');
  const [keyMsg, setKeyMsg] = useState<{ text: string; bad: boolean } | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [editShortcuts, setEditShortcuts] = useState(false);
  const [draft, setDraft] = useState<Shortcuts | null>(null);

  useEffect(() => {
    Promise.all([invoke('settings_get'), invoke('options'), invoke('key_state')])
      .then(([st, o, k]) => {
        setS(st);
        setOptions(o);
        setKeyState(k);
      })
      .catch((e) => setError(errorText(e)));
  }, []);

  async function save(next: S) {
    setS(next);
    setError(null);
    try {
      const stored = await invoke('settings_save', { settings: next });
      setS(stored);
      setSaved(true);
      return stored;
    } catch (e) {
      setError(errorText(e));
      setS(await invoke('settings_get'));
      return null;
    }
  }

  async function replaceKey() {
    if (!key.trim() || checking) return;
    setChecking(true);
    setKeyMsg(null);
    try {
      const c: KeyCheck = await invoke('key_replace', { key });
      if (c.kind === 'valid') {
        setKey('');
        setKeyState(await invoke('key_state'));
        setKeyMsg({ text: `Saved. ${describeCheck(c)}`, bad: false });
      } else {
        setKeyMsg({ text: `${describeCheck(c)} The old key is kept.`, bad: true });
      }
    } catch (e) {
      setKeyMsg({ text: errorText(e), bad: true });
    } finally {
      setChecking(false);
    }
  }

  async function checkStored() {
    setChecking(true);
    setKeyMsg(null);
    try {
      const c = await invoke('key_check');
      setKeyMsg({ text: describeCheck(c), bad: c.kind !== 'valid' });
    } catch (e) {
      setKeyMsg({ text: errorText(e), bad: true });
    } finally {
      setChecking(false);
    }
  }

  async function clearKey() {
    setKey('');
    setKeyState(await invoke('key_clear'));
    setKeyMsg({ text: 'The key was removed from this computer. Answers need a key; add one above.', bad: false });
  }

  return (
    <div style={{ flex: 1, overflow: 'auto' }}>
      <div style={{ maxWidth: 960, padding: '28px 36px', display: 'flex', flexDirection: 'column', gap: 4 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingBottom: 12 }}>
          <h1 style={{ margin: 0, fontSize: 22, fontWeight: 700 }}>Settings</h1>
          <span style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            {saved && <span className="note" role="status">Saved</span>}
            <button type="button" aria-label="Close settings" onClick={onClose} style={{ width: 36, height: 36, borderRadius: 10, border: 0, background: 'var(--field)', display: 'flex', alignItems: 'center', justifyContent: 'center', color: 'var(--text-2)' }}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
            </button>
          </span>
        </div>
        {error && <div role="alert" className="error">{error}</div>}

        <Row title="AI key" about="OpenAI. Encrypted on this computer, never shown again.">
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <input aria-label="API key" type="password" className="field" style={{ flex: 1, height: 40 }} autoComplete="off" spellCheck={false} placeholder={keyState === 'stored' ? '••••••••••••' : 'sk-…'} value={key} onChange={(e) => setKey(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && replaceKey()} />
              <button type="button" className="btn" onClick={replaceKey} disabled={!key.trim() || checking}>
                {checking && key ? 'Checking…' : keyState === 'stored' ? 'Replace' : 'Save'}
              </button>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
              <span className="note" data-testid="key-state">{keyState ? KEY_STATE[keyState] : ''}</span>
              {keyState === 'stored' && (
                <>
                  <button type="button" className="btn small" onClick={checkStored} disabled={checking}>
                    Check
                  </button>
                  <button type="button" className="btn small danger" onClick={clearKey}>
                    Clear key
                  </button>
                </>
              )}
            </div>
            {keyMsg && (
              <span role={keyMsg.bad ? 'alert' : 'status'} className={keyMsg.bad ? 'error' : 'note'}>
                {keyMsg.text}
              </span>
            )}
          </div>
        </Row>

        {s && options && (
          <>
            <Row title="Answer model" about="Fast models only. Live coding uses a deeper model on its own.">
              <Select label="Answer model" showLabel={false} compact value={s.answer_model} onChange={(v) => save({ ...s, answer_model: v })} options={options.models.map((m) => ({ value: m.id, label: m.label }))} />
            </Row>
            <Row title="Response length" about="How much there is to read. Short is fastest to say.">
              <Segmented label="Response length" value={s.response_length} onChange={(v) => save({ ...s, response_length: v })} options={[{ value: 'short', label: 'Short' }, { value: 'default', label: 'Default' }, { value: 'detailed', label: 'Detailed' }]} />
            </Row>
            <Row title="Answer structure" about="Bullets are easier to skim mid-answer and say in your own words.">
              <Segmented label="Answer structure" value={s.answer_structure} onChange={(v) => save({ ...s, answer_structure: v })} options={[{ value: 'paragraphs', label: 'Paragraphs' }, { value: 'bullets', label: 'Bullet points' }]} />
            </Row>
            <Row title="Screenshot and coding replies" about="Quality thinks deeper. Faster caps the depth for a quicker answer.">
              <Segmented label="Screenshot replies" value={s.screenshot_replies} onChange={(v) => save({ ...s, screenshot_replies: v })} options={[{ value: 'quality', label: 'Quality' }, { value: 'faster', label: 'Faster' }]} />
            </Row>
            <Row title="Speech recognition" about="On this device hears words as they’re spoken, which is what makes instant answers possible.">
              <Segmented label="Speech recognition" value={s.speech} onChange={(v) => save({ ...s, speech: v })} options={[{ value: 'on_device', label: 'On this device' }, { value: 'cloud', label: 'Cloud' }]} />
            </Row>
            <Row title="Language" about="What the call is in, and what answers come back in.">
              <Select label="Language" showLabel={false} compact value={s.language} onChange={(v) => save({ ...s, language: v })} options={options.languages.map((l) => ({ value: l, label: l }))} />
            </Row>
            <div style={{ padding: '16px 0' }}>
              <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) 380px', gap: 20, alignItems: 'center' }}>
                <div>
                  <div style={{ fontSize: 15, fontWeight: 600 }}>Shortcuts</div>
                  <div style={{ fontSize: 13, color: 'var(--muted)', lineHeight: 1.5 }}>Show or hide, click-through, screenshot, pause.</div>
                </div>
                <div>
                  <button type="button" className="link" style={{ background: 'none', border: 0, padding: 0, fontSize: 14 }} aria-expanded={editShortcuts} onClick={() => { setEditShortcuts((v) => !v); setDraft(s.shortcuts); }}>
                    {editShortcuts ? 'Done' : 'Edit shortcuts'}
                  </button>
                </div>
              </div>
              {editShortcuts && draft && (
                <div role="group" aria-label="Shortcuts" style={{ marginTop: 14, display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) 220px', gap: '8px 20px', alignItems: 'center' }}>
                  {SHORTCUT_ROWS.map((r) => (
                    <div key={r.key} style={{ display: 'contents' }}>
                      <label htmlFor={`sc-${r.key}`} style={{ fontSize: 14, color: 'var(--text-2)' }}>{r.label}</label>
                      <input
                        id={`sc-${r.key}`}
                        className="field"
                        style={{ height: 36 }}
                        value={draft[r.key]}
                        placeholder="Press keys"
                        onChange={(e) => setDraft({ ...draft, [r.key]: e.target.value })}
                        onKeyDown={(e) => {
                          if (e.key === 'Tab') return;
                          if (e.key === 'Enter' && !e.ctrlKey && !e.altKey && !e.shiftKey) {
                            save({ ...s, shortcuts: draft });
                            return;
                          }
                          const c = comboFrom(e);
                          e.preventDefault();
                          if (c) setDraft({ ...draft, [r.key]: c });
                        }}
                        onBlur={() => draft[r.key] !== s.shortcuts[r.key] && save({ ...s, shortcuts: draft }).then((st) => st && setDraft(st.shortcuts))}
                      />
                    </div>
                  ))}
                  <span className="note" style={{ gridColumn: '1 / -1' }}>Click a box and press the keys. They take effect in a later update, when BrainCue registers them system-wide.</span>
                </div>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
