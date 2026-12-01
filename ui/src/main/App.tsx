import { useEffect, useState, type FormEvent } from 'react';
import { invoke, listen, type AppInfo, type BarStatus, type KeyCheck, type KeyState } from '../ipc';

// M1 skeleton of the main window: store and check the OpenAI key, show and
// hide the live bar. The real first-run screen, Home and Settings are M2.

const KEY_STATE_TEXT: Record<KeyState, string> = {
  missing: 'No key stored',
  stored: 'Key stored (encrypted for this Windows user)',
  unreadable: 'A key is stored but can’t be read on this PC — enter it again',
};

export function describeCheck(c: KeyCheck): string {
  switch (c.kind) {
    case 'valid':
      return `Key works (${c.models} models available)`;
    case 'invalid':
      return 'OpenAI rejected this key';
    case 'unreachable':
      return `Couldn’t reach OpenAI (${c.reason})`;
    case 'unexpected':
      return `Unexpected answer from OpenAI (HTTP ${c.status})`;
  }
}

export function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [keyState, setKeyState] = useState<KeyState | null>(null);
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [check, setCheck] = useState<string | null>(null);
  const [bar, setBar] = useState<BarStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke('app_info').then(setInfo).catch(() => {});
    invoke('key_state').then(setKeyState).catch((e) => setError(String(e)));
    invoke('bar_get').then(setBar).catch(() => {});
    const un = listen('bar://state', setBar);
    return () => {
      un.then((f) => f());
    };
  }, []);

  async function saveAndCheck(e: FormEvent) {
    e.preventDefault();
    if (!key.trim() || busy) return;
    setBusy(true);
    setError(null);
    setCheck(null);
    try {
      setKeyState(await invoke('key_save', { key }));
      setKey(''); // the key leaves the UI as soon as it's stored
      setCheck(describeCheck(await invoke('key_check')));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main style={{ padding: 32, maxWidth: 640 }}>
      <h1 style={{ margin: '0 0 4px' }}>BrainCue</h1>
      <p style={{ margin: '0 0 24px', color: 'var(--muted)' }}>Skeleton build (M1).</p>

      <section aria-label="OpenAI key" style={{ background: 'var(--panel)', borderRadius: 'var(--radius)', padding: 20 }}>
        <h2 style={{ margin: '0 0 8px', fontSize: 18 }}>OpenAI key</h2>
        <p data-testid="key-state" style={{ margin: '0 0 12px', color: 'var(--muted)' }}>
          {keyState ? KEY_STATE_TEXT[keyState] : 'Checking…'}
        </p>
        <form onSubmit={saveAndCheck} style={{ display: 'flex', gap: 8 }}>
          <input
            aria-label="API key"
            type="password"
            autoFocus
            autoComplete="off"
            spellCheck={false}
            placeholder="sk-…"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            style={{ flex: 1 }}
          />
          <button type="submit" disabled={busy || !key.trim()}>
            {busy ? 'Checking…' : 'Save and check'}
          </button>
        </form>
        {check && (
          <p role="status" style={{ margin: '12px 0 0' }}>
            {check}
          </p>
        )}
        {error && (
          <p role="alert" style={{ margin: '12px 0 0', color: 'var(--bad)' }}>
            {error}
          </p>
        )}
      </section>

      <section aria-label="Live bar" style={{ marginTop: 16, background: 'var(--panel)', borderRadius: 'var(--radius)', padding: 20 }}>
        <h2 style={{ margin: '0 0 8px', fontSize: 18 }}>Live bar</h2>
        <p data-testid="bar-state" style={{ margin: '0 0 12px', color: 'var(--muted)' }}>
          {bar ? `${bar.visible ? 'Shown' : 'Hidden'} · ${bar.excluded ? 'hidden from screen share' : 'NOT hidden from screen share'} · ${bar.heals} heals` : '…'}
        </p>
        <div style={{ display: 'flex', gap: 8 }}>
          <button onClick={() => invoke('bar_show').then(setBar)}>Show bar</button>
          <button onClick={() => invoke('bar_hide').then(setBar)}>Hide bar</button>
          <button onClick={() => invoke('region_open')}>Region selector (M6)</button>
        </div>
      </section>

      {info && (
        <p style={{ marginTop: 24, color: 'var(--muted)', fontSize: 13 }}>
          v{info.version} · {info.build} · heal schedule: {info.heal_schedule}
        </p>
      )}
    </main>
  );
}
