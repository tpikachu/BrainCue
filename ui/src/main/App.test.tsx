import { describe, expect, it } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { App, describeCheck } from './App';

const FAKE = 'sk-test-not-a-real-key';

function mockCore(check: unknown = { kind: 'valid', models: 42 }) {
  const calls: { cmd: string; args: unknown }[] = [];
  let stored = false;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'app_info':
          return { version: '0.1.0', build: 'debug', heal_schedule: 'timer-period' };
        case 'key_state':
          return stored ? 'stored' : 'missing';
        case 'key_save':
          stored = true;
          return 'stored';
        case 'key_check':
          return check;
        case 'bar_get':
          return { visible: false, excluded: true, heals: 0 };
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  return calls;
}

describe('main window (offline: mocked core, no network)', () => {
  it('saves the key, clears it from the page, and shows the check result', async () => {
    const calls = mockCore();
    render(<App />);
    await screen.findByText('No key stored');
    const input = screen.getByLabelText('API key');
    await userEvent.type(input, `${FAKE}{Enter}`);
    await screen.findByText('Key works (42 models available)');
    expect(screen.getByTestId('key-state')).toHaveTextContent('Key stored');
    expect(input).toHaveValue('');
    // The key went out exactly once (to be stored) and is never read back.
    const save = calls.filter((c) => c.cmd === 'key_save');
    expect(save).toHaveLength(1);
    expect(save[0].args).toMatchObject({ key: FAKE });
    expect(calls.map((c) => c.cmd)).toContain('key_check');
    expect(document.body.innerHTML).not.toContain(FAKE);
  });

  it('says plainly when the key is rejected or the provider is unreachable', async () => {
    expect(describeCheck({ kind: 'invalid' })).toBe('OpenAI rejected this key');
    expect(describeCheck({ kind: 'unreachable', reason: 'could not connect' })).toBe('Couldn’t reach OpenAI (could not connect)');
    expect(describeCheck({ kind: 'unexpected', status: 500 })).toBe('Unexpected answer from OpenAI (HTTP 500)');
    mockCore({ kind: 'invalid' });
    render(<App />);
    await userEvent.type(await screen.findByLabelText('API key'), `${FAKE}{Enter}`);
    await screen.findByText('OpenAI rejected this key');
  });

  it('shows the bar state the core reports', async () => {
    mockCore();
    render(<App />);
    await waitFor(() => expect(screen.getByTestId('bar-state')).toHaveTextContent('Hidden · hidden from screen share · 0 heals'));
  });
});
