import { describe, expect, it } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import type { LiveSession } from '../ipc';
import { Bar, clock } from './Bar';

const LIVE: LiveSession = {
  id: 7,
  kind: 'interview',
  label: 'Interview · Live',
  title: 'Acme · Backend Engineer',
  started_at: Math.floor(Date.now() / 1000) - 42,
  show_card: true,
  shortcuts: [
    { id: 'Ctrl+Shift+U', label: 'Screenshot an area, for a coding question or a diagram' },
    { id: 'Ctrl+Shift+H', label: 'Hide or show BrainCue' },
    { id: 'Ctrl+Enter', label: 'Answer what was just said, now' },
  ],
};

function mockCore(live: LiveSession | null = LIVE) {
  const calls: string[] = [];
  mockIPC(
    (cmd) => {
      calls.push(cmd);
      if (cmd === 'typing_begin') return { on: true, focus_ok: true, ms: 3 };
      if (cmd === 'typing_end') return { on: false, focus_ok: true, ms: 7 };
      if (cmd === 'session_live') return live;
      return null;
    },
    { shouldMockEvents: true },
  );
  return calls;
}

describe('live bar, idle (offline: mocked core)', () => {
  it('shows the session, a running timer, Hidden, and the one-time shortcut card', async () => {
    const calls = mockCore();
    render(<Bar />);
    expect(await screen.findByText(/Acme · Backend Engineer/)).toBeInTheDocument();
    expect(screen.getByTestId('status')).toHaveTextContent(/Ready · 0:4\d/);
    expect(screen.getByLabelText('Hidden from screen share')).toBeInTheDocument();
    const card = screen.getByRole('region', { name: 'Shortcuts' });
    expect(card).toHaveTextContent('Ctrl + Shift + U');
    expect(card).toHaveTextContent('Answer what was just said, now');
    await userEvent.click(screen.getByRole('button', { name: 'Got it' }));
    expect(screen.queryByRole('region', { name: 'Shortcuts' })).toBeNull();
    expect(calls).toContain('card_dismiss');
  });

  it('End session asks the core to end it', async () => {
    const calls = mockCore();
    render(<Bar />);
    await screen.findByText(/Acme/);
    await userEvent.click(screen.getByRole('button', { name: 'End session' }));
    await waitFor(() => expect(calls).toContain('session_end'));
  });

  it('picks up a session started after it loaded', async () => {
    mockCore(null);
    render(<Bar />);
    await screen.findByText(/No session/);
    await act(() => emit('session://started', { ...LIVE, title: 'Weekly sync', show_card: false }));
    expect(await screen.findByText(/Weekly sync/)).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Shortcuts' })).toBeNull();
  });

  it('Ask takes the focus through the core first, then Enter gives it back', async () => {
    const calls = mockCore();
    render(<Bar />);
    const ask = screen.getByLabelText('Ask');
    fireEvent.mouseDown(ask);
    await waitFor(() => expect(ask).toHaveFocus());
    // The field only got the focus after the core took it (typing_begin).
    expect(calls).toContain('typing_begin');
    expect(calls).not.toContain('typing_end');
    expect(ask).toHaveAttribute('data-typing', 'on');
    await userEvent.type(ask, 'why{Enter}');
    await waitFor(() => expect(calls).toContain('typing_end'));
    expect(ask).not.toHaveFocus();
    expect(ask).toHaveAttribute('data-typing', 'off');
  });

  it('Esc ends typing mode too', async () => {
    const calls = mockCore();
    render(<Bar />);
    const ask = screen.getByLabelText('Ask');
    fireEvent.mouseDown(ask);
    await waitFor(() => expect(ask).toHaveFocus());
    await userEvent.keyboard('{Escape}');
    await waitFor(() => expect(calls).toContain('typing_end'));
  });

  it('when the core reports the user went elsewhere, the field is blurred', async () => {
    mockCore();
    render(<Bar />);
    const ask = screen.getByLabelText('Ask');
    fireEvent.mouseDown(ask);
    await waitFor(() => expect(ask).toHaveFocus());
    await act(() => emit('typing://ended', { by: 'deactivated' }));
    await waitFor(() => expect(ask).not.toHaveFocus());
    expect(ask).toHaveAttribute('data-typing', 'off');
  });

  it('has no context menu, no native <select> and no title tooltips', () => {
    mockCore();
    render(<Bar />);
    const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    document.body.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    expect(document.querySelector('select')).toBeNull();
    expect(document.querySelector('[title]')).toBeNull();
  });

  it('formats the timer', () => {
    expect(clock(0)).toBe('0:00');
    expect(clock(42)).toBe('0:42');
    expect(clock(3725)).toBe('1:02:05');
  });
});

describe('answers under the bar (M5, offline)', () => {
  const card = (rev: number, first: string, extra: Partial<import('../ipc').CardUpdate> = {}): import('../ipc').CardUpdate => ({
    card: 1,
    rev,
    path: 'fresh',
    view: { first_line: first, first_complete: first.length > 0, points: [] },
    sources: [],
    state: first ? 'streaming' : 'waiting',
    ...extra,
  });

  function core() {
    const calls: { cmd: string; args: unknown }[] = [];
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args });
        if (cmd === 'session_live') return LIVE;
        if (cmd === 'typing_begin') return { on: true, focus_ok: true, ms: 3 };
        if (cmd === 'typing_end') return { on: false, focus_ok: true, ms: 3 };
        return null;
      },
      { shouldMockEvents: true },
    );
    return calls;
  }

  it('shows the newest revision, reports its paint once, and never goes back to an older one', async () => {
    const calls = core();
    render(<Bar />);
    await screen.findByText(/Acme/);
    await act(() => emit('answer://card', card(1, '')));
    expect(await screen.findByText('Thinking…')).toBeInTheDocument();
    // The shortcut card makes way for the answer.
    expect(screen.queryByRole('region', { name: 'Shortcuts' })).toBeNull();
    await act(() => emit('answer://card', card(2, 'I led the ledger move to Postgres.', {
      view: { first_line: 'I led the ledger move to Postgres.', first_complete: true, points: ['Dual writes for two weeks.'] },
      sources: [{ mark: '[1]', name: 'Project notes', side: 'own', passage: 'Dual-write window of two weeks.' }],
    })));
    expect(await screen.findByTestId('first-line')).toHaveTextContent('I led the ledger move to Postgres.');
    expect(screen.getByText('Dual writes for two weeks.')).toBeInTheDocument();
    expect(screen.getByLabelText('Sources')).toHaveTextContent('[1] Project notes: Dual-write window of two weeks.');
    await waitFor(() => expect(calls.filter((c) => c.cmd === 'answer_painted')).toHaveLength(1));
    expect(calls.find((c) => c.cmd === 'answer_painted')?.args).toEqual({ card: 1, rev: 2 });
    // A late update for the replaced revision 1 is ignored.
    await act(() => emit('answer://card', card(1, 'STALE TEXT')));
    expect(screen.queryByText('STALE TEXT')).toBeNull();
    // More text in the same revision: no second paint report.
    await act(() => emit('answer://card', card(2, 'I led the ledger move to Postgres.', { view: { first_line: 'I led the ledger move to Postgres.', first_complete: true, points: ['Dual writes.', 'One flag.'] } })));
    await new Promise((r) => setTimeout(r, 50));
    expect(calls.filter((c) => c.cmd === 'answer_painted')).toHaveLength(1);
  });

  it('Ask sends the typed question when Enter gives the focus back', async () => {
    const calls = core();
    render(<Bar />);
    const ask = screen.getByLabelText('Ask');
    fireEvent.mouseDown(ask);
    await waitFor(() => expect(ask).toHaveFocus());
    await userEvent.type(ask, 'How do you handle on-call?{Enter}');
    await waitFor(() => expect(calls.some((c) => c.cmd === 'ask')).toBe(true));
    expect(calls.find((c) => c.cmd === 'ask')?.args).toEqual({ text: 'How do you handle on-call?' });
    expect(ask).toHaveValue('');
    // Esc gives the focus back without asking.
    fireEvent.mouseDown(ask);
    await waitFor(() => expect(ask).toHaveFocus());
    await userEvent.type(ask, 'never mind{Escape}');
    await new Promise((r) => setTimeout(r, 20));
    expect(calls.filter((c) => c.cmd === 'ask')).toHaveLength(1);
  });

  it('a failed answer says so in one line', async () => {
    core();
    render(<Bar />);
    await act(() => emit('answer://card', card(3, '', { state: 'failed' })));
    expect(await screen.findByText(/Couldn’t get an answer/)).toBeInTheDocument();
  });
});
