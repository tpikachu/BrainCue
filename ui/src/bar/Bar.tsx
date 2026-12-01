import { useEffect, useRef, useState } from 'react';
import { invoke, listen } from '../ipc';

// M1 skeleton of the live bar (the real one is M6). What it already obeys:
// - HTML controls only — a custom dropdown, never a native <select>;
// - no context menu (also off at the WebView2 level);
// - typing mode: a press on Ask takes the focus ON PURPOSE (the core), Enter
//   or Esc gives it back to the exact window that had it, and clicking away
//   ends it too (the core blurs the page and sends `typing://ended`).

const LENGTHS = ['Short', 'Default', 'Detailed'] as const;

export function Bar() {
  const [open, setOpen] = useState(false);
  const [length, setLength] = useState<(typeof LENGTHS)[number]>('Default');
  const [typing, setTyping] = useState(false);
  const ask = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const block = (e: MouseEvent) => e.preventDefault();
    document.addEventListener('contextmenu', block);
    const un = listen('typing://ended', () => {
      setTyping(false);
      ask.current?.blur();
    });
    return () => {
      document.removeEventListener('contextmenu', block);
      un.then((f) => f());
    };
  }, []);

  async function beginTyping(e: React.MouseEvent) {
    e.preventDefault(); // focus only once the core has taken it
    const r = await invoke('typing_begin');
    if (r.on) {
      setTyping(true);
      ask.current?.focus();
    }
  }

  async function endTyping() {
    setTyping(false);
    ask.current?.blur();
    await invoke('typing_end');
  }

  return (
    <div
      style={{
        boxSizing: 'border-box', margin: 6, height: 52, display: 'flex', alignItems: 'center', gap: 10,
        padding: '0 12px', borderRadius: 14, background: 'rgba(18,18,24,0.82)', boxShadow: '0 6px 18px rgba(0,0,0,0.45)',
        color: 'var(--text)', fontSize: 14, userSelect: 'none',
      }}
    >
      <span aria-hidden style={{ width: 8, height: 8, borderRadius: 4, background: 'var(--ok)' }} />
      <span style={{ flex: 1, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>Live bar (M1 skeleton)</span>

      <div style={{ position: 'relative' }}>
        <button aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
          {length} ▾
        </button>
        {open && (
          <ul role="listbox" aria-label="Answer length" style={{ position: 'absolute', top: 36, left: 0, margin: 0, padding: 4, listStyle: 'none', background: '#1d1d25', borderRadius: 8, zIndex: 1 }}>
            {LENGTHS.map((l) => (
              <li
                key={l}
                role="option"
                aria-selected={l === length}
                onClick={() => {
                  setLength(l);
                  setOpen(false);
                }}
                style={{ padding: '6px 10px', cursor: 'pointer', whiteSpace: 'nowrap' }}
              >
                {l}
              </li>
            ))}
          </ul>
        )}
      </div>

      <input
        ref={ask}
        aria-label="Ask"
        placeholder="Ask…"
        style={{ width: 180 }}
        data-typing={typing ? 'on' : 'off'}
        onMouseDown={beginTyping}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === 'Escape') void endTyping();
        }}
      />
    </div>
  );
}
