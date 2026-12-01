import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { Bar } from './Bar';

function mockCore() {
  const calls: string[] = [];
  mockIPC(
    (cmd) => {
      calls.push(cmd);
      if (cmd === 'typing_begin') return { on: true, focus_ok: true, ms: 3 };
      if (cmd === 'typing_end') return { on: false, focus_ok: true, ms: 7 };
      return null;
    },
    { shouldMockEvents: true },
  );
  return calls;
}

describe('live bar (offline: mocked core)', () => {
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
    await emit('typing://ended', { by: 'deactivated' });
    await waitFor(() => expect(ask).not.toHaveFocus());
    expect(ask).toHaveAttribute('data-typing', 'off');
  });

  it('has no context menu and no native <select>', () => {
    mockCore();
    render(<Bar />);
    const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    document.body.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    expect(document.querySelector('select')).toBeNull();
  });

  it('the custom dropdown opens, chooses and closes', async () => {
    mockCore();
    render(<Bar />);
    await userEvent.click(screen.getByRole('button', { name: /Default/ }));
    await userEvent.click(screen.getByRole('option', { name: 'Short' }));
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(screen.getByRole('button', { name: /Short/ })).toBeInTheDocument();
  });
});
