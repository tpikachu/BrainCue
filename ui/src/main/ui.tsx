// Shared pieces of the main window. HTML controls only: the select is a
// listbox drawn by the page (no native <select>), as in the bar.
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';

export function Logo() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="var(--accent-ring)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="12" cy="12" r="9" />
      <path d="M8 12h8M12 8v8" />
    </svg>
  );
}

export function Chevron({ up = false }: { up?: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--accent-text)" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d={up ? 'M6 15l6-6 6 6' : 'M6 9l6 6 6-6'} />
    </svg>
  );
}

export interface Option<T extends string> {
  value: T;
  label: string;
  group?: string;
  disabled?: boolean;
  hint?: string;
}

/** A custom select: a button that opens a listbox. Arrow keys, Enter, Esc. */
export function Select<T extends string>(props: {
  label: string;
  value: T;
  options: Option<T>[];
  onChange: (v: T) => void;
  compact?: boolean;
  id?: string;
  showLabel?: boolean;
  /** What the closed button says, when not the option's own label. */
  display?: string;
}) {
  const { label, value, options, onChange, compact } = props;
  const [open, setOpen] = useState(false);
  const enabled = options.filter((o) => !o.disabled);
  const [active, setActive] = useState(() => Math.max(0, enabled.findIndex((o) => o.value === value)));
  const ref = useRef<HTMLDivElement>(null);
  const autoId = useId();
  const id = props.id ?? autoId;
  const current = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', close);
    return () => document.removeEventListener('mousedown', close);
  }, [open]);

  function choose(o: Option<T>) {
    if (o.disabled) return;
    onChange(o.value);
    setOpen(false);
  }

  function onKey(e: React.KeyboardEvent) {
    if (e.key === 'Escape') {
      setOpen(false);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) {
        setOpen(true);
        return;
      }
      const d = e.key === 'ArrowDown' ? 1 : -1;
      setActive((a) => (a + d + enabled.length) % enabled.length);
    } else if ((e.key === 'Enter' || e.key === ' ') && open) {
      e.preventDefault();
      const o = enabled[active];
      if (o) choose(o);
    }
  }

  let lastGroup: string | undefined;
  return (
    <div className={`select${compact ? ' compact' : ''}`} ref={ref}>
      {props.showLabel !== false && (
        <label htmlFor={id} className="label" style={{ display: 'block', marginBottom: 6 }}>
          {label}
        </label>
      )}
      <button
        id={id}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={props.showLabel === false ? label : undefined}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={onKey}
      >
        <span>{props.display ?? current?.label ?? value}</span>
        <Chevron up={open} />
      </button>
      {open && (
        <div role="listbox" aria-label={label} className="listbox">
          {options.map((o) => {
            const header = o.group && o.group !== lastGroup ? o.group : null;
            lastGroup = o.group;
            const idx = enabled.indexOf(o);
            return (
              <div key={o.value} style={{ display: 'contents' }}>
                {header && <span className="group">{header}</span>}
                <div
                  role="option"
                  aria-selected={o.value === value}
                  aria-disabled={o.disabled || undefined}
                  className={idx === active ? 'active' : undefined}
                  onClick={() => choose(o)}
                >
                  {o.label}
                  {o.value === value && !o.disabled ? <span className="hint">Selected</span> : o.hint ? <span className="hint">{o.hint}</span> : null}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

/** Pressed-button group (Settings rows). */
export function Segmented<T extends string>(props: { label: string; value: T; options: { value: T; label: string }[]; onChange: (v: T) => void }) {
  return (
    <div role="group" aria-label={props.label} className="seg" style={{ gridTemplateColumns: `repeat(${props.options.length}, minmax(0, 1fr))` }}>
      {props.options.map((o) => (
        <button key={o.value} type="button" aria-pressed={o.value === props.value} onClick={() => props.onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** A small confirm dialog (delete). */
export function Confirm(props: { title: string; body: ReactNode; confirm: string; onConfirm: () => void; onCancel: () => void }) {
  const ok = useRef<HTMLButtonElement>(null);
  useEffect(() => ok.current?.focus(), []);
  return (
    <div className="dialog-backdrop" onMouseDown={props.onCancel}>
      <div role="alertdialog" aria-modal="true" aria-label={props.title} className="dialog" onMouseDown={(e) => e.stopPropagation()} onKeyDown={(e) => e.key === 'Escape' && props.onCancel()}>
        <h2>{props.title}</h2>
        <div style={{ fontSize: 14, color: 'var(--text-2)', lineHeight: 1.5 }}>{props.body}</div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <button type="button" className="btn" onClick={props.onCancel}>
            Cancel
          </button>
          <button ref={ok} type="button" className="btn danger" onClick={props.onConfirm}>
            {props.confirm}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Messages that need reading (failed files): stays until dismissed. */
export function Toast(props: { lines: string[]; onClose: () => void }) {
  if (props.lines.length === 0) return null;
  return (
    <div role="status" className="toast">
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 4 }}>
        {props.lines.map((l, i) => (
          <span key={i}>{l}</span>
        ))}
      </div>
      <button type="button" className="btn small" onClick={props.onClose}>
        OK
      </button>
    </div>
  );
}
