// The minimal answer display under the bar (M5): enough to paint the first
// sentence, time it, and show where the answer came from. The real answer
// card (Shorter, More detail, earlier answers) is M6; keep this one small and
// replaceable.
import { useEffect, useRef } from 'react';
import { invoke, type CardUpdate } from '../ipc';

const PATH_LABEL: Record<string, string> = {
  early_match: 'Prepared',
  prepared: 'Prepared',
  speculative: 'Live',
  fresh: 'Live',
};

/** Keep only the newest revision of each card; returns the new map. */
export function mergeCard(cards: Map<number, CardUpdate>, u: CardUpdate): Map<number, CardUpdate> {
  const old = cards.get(u.card);
  if (old && old.rev > u.rev) return cards; // an older revision never replaces a newer one
  const next = new Map(cards);
  next.set(u.card, u);
  return next;
}

export function Answer({ card }: { card: CardUpdate }) {
  const reported = useRef<string | null>(null);
  const { view } = card;
  const ready = view.first_complete && view.first_line.length > 0;

  // Report the paint of this revision's first sentence once, after it is on
  // screen (two animation frames: React committed, the browser painted).
  useEffect(() => {
    const tag = `${card.card}:${card.rev}`;
    if (!ready || reported.current === tag) return;
    reported.current = tag;
    let f2 = 0;
    const f1 = requestAnimationFrame(() => {
      f2 = requestAnimationFrame(() => {
        invoke('answer_painted', { card: card.card, rev: card.rev }).catch(() => {});
      });
    });
    return () => {
      cancelAnimationFrame(f1);
      cancelAnimationFrame(f2);
    };
  }, [card.card, card.rev, ready]);

  return (
    <div
      role="region"
      aria-label="Answer"
      data-card={card.card}
      data-rev={card.rev}
      style={{ boxSizing: 'border-box', padding: '14px 16px', borderRadius: 14, border: '1px solid var(--field-line)', background: 'color-mix(in srgb, var(--panel) 96%, transparent)', display: 'flex', flexDirection: 'column', gap: 8 }}
    >
      {card.state === 'withdrawn' ? null : card.state === 'failed' && !view.first_line ? (
        <span style={{ fontSize: 14, color: 'var(--bad)' }}>Couldn’t get an answer. Check your key in Settings, or ask again.</span>
      ) : !view.first_line ? (
        <span style={{ fontSize: 14, color: 'var(--faint)' }} aria-live="polite">
          Thinking…
        </span>
      ) : (
        <>
          <span data-testid="first-line" style={{ fontSize: 18, fontWeight: 600, lineHeight: 1.35 }}>
            {view.first_line}
          </span>
          {view.points.length > 0 && (
            <ul style={{ margin: 0, paddingLeft: 18, display: 'flex', flexDirection: 'column', gap: 4, fontSize: 14, color: 'var(--text-2)' }}>
              {view.points.map((p, i) => (
                <li key={i}>{p}</li>
              ))}
            </ul>
          )}
          {card.sources.length > 0 && (
            <div aria-label="Sources" style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: 'var(--faint)' }}>
              {card.sources.map((s) => (
                <span key={s.mark}>
                  <span style={{ fontWeight: 600, color: 'var(--muted)' }}>
                    {s.mark} {s.name}:
                  </span>{' '}
                  {s.passage}
                </span>
              ))}
            </div>
          )}
          <span style={{ fontSize: 11, color: 'var(--faint)', alignSelf: 'flex-end' }}>{card.path ? PATH_LABEL[card.path] : ''}</span>
        </>
      )}
    </div>
  );
}
