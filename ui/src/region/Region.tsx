import { useEffect } from 'react';
import { invoke } from '../ipc';

// The region selector (M6): pick an area of the screen for a screenshot.
// M1: a placeholder that closes on Esc.
export function Region() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') void invoke('region_close');
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  return (
    <div style={{ height: '100%', display: 'grid', placeItems: 'center', background: 'rgba(0,0,0,0.35)', color: 'var(--text)' }}>
      <p>Region selector — built in M6. Press Esc to close.</p>
    </div>
  );
}
