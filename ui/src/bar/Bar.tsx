import { useEffect, useRef, useState } from 'react';
import { invoke, listen, type CardUpdate, type LiveSession } from '../ipc';
import { Answer, mergeCard } from './Answer';

// The live bar in its idle state (design: LiveIdle.dc.html), M2. Audio (M3),
// answers (M5) and the ⋯ menu (M6) come later; End session sits in the bar
// for now. What it obeys from M0/M1:
// - HTML controls only — never a native <select> or title tooltip;
// - no context menu (also off at the WebView2 level);
// - typing mode: a press on Ask takes the focus ON PURPOSE (the core), Enter
//   or Esc gives it back to the exact window that had it, and clicking away
//   ends it too (the core blurs the page and sends `typing://ended`).

export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

export function Bar() {
  const [live, setLive] = useState<LiveSession | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [typing, setTyping] = useState(false);
  const [ending, setEnding] = useState(false);
  const ask = useRef<HTMLInputElement>(null);
  const [cards, setCards] = useState<Map<number, CardUpdate>>(new Map());
  const box = useRef<HTMLDivElement>(null);
  const lastHeight = useRef(0);

  useEffect(() => {
    const block = (e: MouseEvent) => e.preventDefault();
    document.addEventListener('contextmenu', block);
    invoke('session_live').then(setLive).catch(() => {});
    const subs = [
      listen('typing://ended', () => {
        setTyping(false);
        ask.current?.blur();
      }),
      listen('session://started', (l) => {
        setLive(l);
        setEnding(false);
      }),
      listen('session://ended', () => {
        setLive(null);
        setCards(new Map());
      }),
      listen('answer://card', (u) => setCards((m) => mergeCard(m, u))),
    ];
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => {
      document.removeEventListener('contextmenu', block);
      window.clearInterval(t);
      subs.forEach((p) => p.then((f) => f()));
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

  async function endTyping(send: boolean) {
    const text = ask.current?.value.trim() ?? '';
    setTyping(false);
    ask.current?.blur();
    await invoke('typing_end');
    if (send && text && ask.current) {
      ask.current.value = '';
      await invoke('ask', { text }).catch(() => {});
    }
  }

  // The window follows the content: the answer drops down under the bar.
  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      const h = Math.ceil(el.getBoundingClientRect().height) + 16;
      if (Math.abs(h - lastHeight.current) > 2) {
        lastHeight.current = h;
        invoke('bar_set_height', { height: h }).catch(() => {});
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // The newest question's card.
  const current = [...cards.values()].sort((a, b) => b.card - a.card)[0];

  async function end() {
    setEnding(true);
    try {
      await invoke('session_end');
    } finally {
      setEnding(false);
    }
  }

  async function gotIt() {
    setLive((l) => (l ? { ...l, show_card: false } : l));
    await invoke('card_dismiss');
  }

  const elapsed = live ? now / 1000 - live.started_at : 0;
  return (
    <div ref={box} style={{ margin: 8, display: 'flex', flexDirection: 'column', gap: 8, color: 'var(--text)' }}>
      <div
        style={{
          height: 56, boxSizing: 'border-box', padding: '0 8px 0 16px', borderRadius: 16, border: '1px solid var(--field-line)',
          background: 'color-mix(in srgb, var(--chrome) 94%, transparent)', display: 'flex', alignItems: 'center', gap: 12,
          boxShadow: '0 12px 32px rgba(0,0,0,0.45)', fontSize: 14, userSelect: 'none',
        }}
      >
        <span aria-hidden style={{ width: 9, height: 9, borderRadius: 5, background: 'var(--ok)', flex: 'none' }} />
        <span style={{ fontSize: 13, fontWeight: 600, whiteSpace: 'nowrap' }} data-testid="status">
          Ready · {clock(elapsed)}
        </span>
        <span aria-hidden style={{ width: 1, height: 24, background: 'var(--field-line)', flex: 'none' }} />
        <span style={{ flex: 1, minWidth: 0, color: 'var(--faint)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {live ? live.title : 'No session'} · captions start when audio is connected
        </span>
        <input
          ref={ask}
          aria-label="Ask"
          placeholder="Ask…"
          className="field"
          style={{ width: 150, height: 40 }}
          data-typing={typing ? 'on' : 'off'}
          onMouseDown={beginTyping}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void endTyping(true);
            else if (e.key === 'Escape') void endTyping(false);
          }}
        />
        <span
          aria-label="Hidden from screen share"
          style={{ height: 40, padding: '0 10px', borderRadius: 10, background: 'var(--accent-soft)', color: 'var(--accent-text)', fontSize: 12, fontWeight: 600, display: 'flex', alignItems: 'center', gap: 6 }}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
            <path d="M3 3l18 18M10.6 10.6a2 2 0 0 0 2.8 2.8M9.9 5.1A10 10 0 0 1 12 5c5 0 9 5 9 7a11 11 0 0 1-2.2 3.1M6.6 6.6C4.4 8 3 10.4 3 12c0 2 4 7 9 7a9.7 9.7 0 0 0 5.4-1.6" />
          </svg>
          Hidden
        </span>
        <button
          type="button"
          onClick={end}
          disabled={!live || ending}
          style={{ height: 40, padding: '0 12px', borderRadius: 10, border: '1px solid var(--bad-line)', background: 'transparent', color: 'var(--bad)', fontSize: 13, fontWeight: 600 }}
        >
          End session
        </button>
      </div>

      {current && current.state !== 'withdrawn' && <Answer card={current} />}

      {live?.show_card && !current && (
        <div role="region" aria-label="Shortcuts" style={{ boxSizing: 'border-box', padding: 16, borderRadius: 14, border: '1px solid var(--field-line)', background: 'color-mix(in srgb, var(--panel) 94%, transparent)', display: 'flex', flexDirection: 'column', gap: 10 }}>
          <span style={{ fontSize: 14, fontWeight: 600 }}>Answers drop down here, right under the camera, as the question is asked.</span>
          <div style={{ display: 'grid', gridTemplateColumns: '150px minmax(0, 1fr)', gap: '8px 14px', fontSize: 13, color: 'var(--text-2)', alignItems: 'center' }}>
            {live.shortcuts.map((s) => (
              <div key={s.id} style={{ display: 'contents' }}>
                <span style={{ fontSize: 12, fontWeight: 600, padding: '3px 8px', borderRadius: 6, background: 'var(--field)', justifySelf: 'start' }}>{s.id.split('+').join(' + ')}</span>
                <span>{s.label}</span>
              </div>
            ))}
          </div>
          <button type="button" onClick={gotIt} style={{ alignSelf: 'flex-end', height: 34, padding: '0 14px', borderRadius: 8, border: 0, background: 'var(--accent)', color: 'var(--on-accent)', fontSize: 13, fontWeight: 600 }}>
            Got it
          </button>
        </div>
      )}
    </div>
  );
}
