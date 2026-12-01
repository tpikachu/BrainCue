// Settings (offline: fake core, no network). Every setting is changed, saved
// through the core, and read back after the page is mounted again (a
// restart, as far as the UI is concerned; the Rust tests cover the store
// reopening).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { fakeCore } from '../test/fakeCore';
import { resetFiles } from '../test/filesMock';
import { App } from './App';
import { comboFrom } from './Settings';

vi.mock('./files', () => import('../test/filesMock'));

beforeEach(() => {
  resetFiles();
  window.history.replaceState(null, '', '#/settings');
});

const pressed = (group: string) => within(screen.getByRole('group', { name: group })).getByRole('button', { pressed: true });

describe('Settings', () => {
  it('shows the design’s defaults', async () => {
    fakeCore({ profiles: ['Alex'] });
    render(<App />);
    await screen.findByRole('heading', { name: 'Settings' });
    expect(await screen.findByRole('button', { name: 'Answer model' })).toHaveTextContent('GPT-6 Luna · Fast');
    expect(pressed('Response length')).toHaveTextContent('Short');
    expect(pressed('Answer structure')).toHaveTextContent('Bullet points');
    expect(pressed('Screenshot replies')).toHaveTextContent('Quality');
    expect(pressed('Speech recognition')).toHaveTextContent('On this device');
    expect(screen.getByRole('button', { name: 'Language' })).toHaveTextContent('English');
  });

  it('every setting is saved and read back after a restart', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    const { unmount } = render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Answer model' }));
    await userEvent.click(screen.getByRole('option', { name: 'GPT-6.1 Terra · Stronger' }));
    await userEvent.click(within(screen.getByRole('group', { name: 'Response length' })).getByRole('button', { name: 'Detailed' }));
    await userEvent.click(within(screen.getByRole('group', { name: 'Answer structure' })).getByRole('button', { name: 'Paragraphs' }));
    await userEvent.click(within(screen.getByRole('group', { name: 'Screenshot replies' })).getByRole('button', { name: 'Faster' }));
    await userEvent.click(within(screen.getByRole('group', { name: 'Speech recognition' })).getByRole('button', { name: 'Cloud' }));
    await userEvent.click(screen.getByRole('button', { name: 'Language' }));
    await userEvent.click(screen.getByRole('option', { name: 'German' }));
    await userEvent.click(screen.getByRole('button', { name: 'Edit shortcuts' }));
    const pause = screen.getByLabelText('Pause');
    await userEvent.click(pause);
    await userEvent.keyboard('{Control>}{Alt>}p{/Alt}{/Control}');
    expect(pause).toHaveValue('Ctrl+Alt+P');
    await userEvent.tab();
    await waitFor(() => expect(core.state.settings.shortcuts.pause).toBe('Ctrl+Alt+P'));
    expect(core.state.settings).toMatchObject({
      answer_model: 'gpt-6.1-terra',
      response_length: 'detailed',
      answer_structure: 'paragraphs',
      screenshot_replies: 'faster',
      speech: 'cloud',
      language: 'German',
    });

    unmount();
    render(<App />);
    expect(await screen.findByRole('button', { name: 'Answer model' })).toHaveTextContent('GPT-6.1 Terra · Stronger');
    expect(pressed('Response length')).toHaveTextContent('Detailed');
    expect(pressed('Answer structure')).toHaveTextContent('Paragraphs');
    expect(pressed('Screenshot replies')).toHaveTextContent('Faster');
    expect(pressed('Speech recognition')).toHaveTextContent('Cloud');
    expect(screen.getByRole('button', { name: 'Language' })).toHaveTextContent('German');
    await userEvent.click(screen.getByRole('button', { name: 'Edit shortcuts' }));
    expect(screen.getByLabelText('Pause')).toHaveValue('Ctrl+Alt+P');
    expect(screen.getByLabelText('Hide or show BrainCue')).toHaveValue('Ctrl+Shift+H');
  });

  it('a shortcut used twice is refused with the reason, and the stored one stays', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Edit shortcuts' }));
    const pause = screen.getByLabelText('Pause');
    await userEvent.click(pause);
    await userEvent.keyboard('{Control>}{Shift>}h{/Shift}{/Control}');
    await userEvent.tab();
    expect(await screen.findByRole('alert')).toHaveTextContent('Ctrl+Shift+H is used twice.');
    expect(core.state.settings.shortcuts.pause).toBe('Ctrl+Shift+P');
  });

  it('AI key: replace checks the new key first; a rejected one keeps the old key; Clear key removes it', async () => {
    const core = fakeCore({ profiles: ['Alex'], check: { kind: 'invalid' } });
    render(<App />);
    expect(await screen.findByTestId('key-state')).toHaveTextContent('A key is stored');
    await userEvent.type(screen.getByLabelText('API key'), 'sk-test-new');
    await userEvent.click(screen.getByRole('button', { name: 'Replace' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('OpenAI rejected this key. Check that you copied all of it, and that it hasn’t been revoked. The old key is kept.');
    expect(core.last('key_replace')).toEqual({ key: 'sk-test-new' });
    await userEvent.click(screen.getByRole('button', { name: 'Clear key' }));
    expect(await screen.findByTestId('key-state')).toHaveTextContent('No key stored.');
    expect(core.state.key).toBe('missing');
    expect(document.body.innerHTML).not.toContain('sk-test-new"');
  });

  it('AI key: a working key is saved and the field empties', async () => {
    fakeCore({ profiles: ['Alex'] });
    render(<App />);
    const input = await screen.findByLabelText('API key');
    await userEvent.type(input, 'sk-test-good{Enter}');
    expect(await screen.findByText('Saved. Key works (3 models available).')).toBeInTheDocument();
    expect(input).toHaveValue('');
  });

  it('closes back to Home', async () => {
    fakeCore({ profiles: ['Alex'] });
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Close settings' }));
    expect(await screen.findByRole('heading', { name: 'Start a session' })).toBeInTheDocument();
  });

  it('records key presses as shortcuts', () => {
    const k = (key: string, m: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
      comboFrom({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...m });
    expect(k('h', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+H');
    expect(k('F6')).toBe('F6');
    expect(k('Enter', { ctrlKey: true })).toBe('Ctrl+Enter');
    expect(k('Control', { ctrlKey: true })).toBeNull();
  });
});
