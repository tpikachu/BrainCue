// First run (offline: fake core, no network).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { fakeCore } from '../test/fakeCore';
import { dropFiles, resetFiles, willPick } from '../test/filesMock';
import { App } from './App';

vi.mock('./files', () => import('../test/filesMock'));

const FAKE = 'sk-test-not-a-real-key';

beforeEach(() => {
  resetFiles();
  window.history.replaceState(null, '', '#');
});

describe('first run', () => {
  it('is one screen: name, optional résumé, key; Continue checks the key and lands on Home', async () => {
    const core = fakeCore();
    render(<App />);
    const name = await screen.findByLabelText('Your name');
    expect(name).toHaveFocus();
    await userEvent.type(name, 'Alex Morgan');
    willPick('C:\\cv\\Alex Morgan cv.pdf');
    await userEvent.click(screen.getByRole('button', { name: 'Add a résumé' }));
    expect(screen.getByRole('button', { name: /Résumé: Alex Morgan cv\.pdf/ })).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('OpenAI API key'), FAKE);
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await screen.findByRole('heading', { name: 'Start a session' });
    expect(core.last('first_run')).toEqual({ name: 'Alex Morgan', key: FAKE, resume: 'C:\\cv\\Alex Morgan cv.pdf', skipCheck: false });
    expect(await screen.findByText('Alex Morgan cv')).toBeInTheDocument();
    expect(screen.getByText('Default résumé')).toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain(FAKE);
  });

  it('a rejected key says why and keeps what was typed; nothing is saved', async () => {
    const core = fakeCore({ check: { kind: 'invalid' } });
    render(<App />);
    await userEvent.type(await screen.findByLabelText('Your name'), 'Alex');
    await userEvent.type(screen.getByLabelText('OpenAI API key'), FAKE);
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('OpenAI rejected this key');
    expect(screen.getByLabelText('Your name')).toHaveValue('Alex');
    expect(screen.getByLabelText('OpenAI API key')).toHaveValue(FAKE);
    expect(core.state.profiles).toHaveLength(0);
    expect(core.state.key).toBe('missing');
  });

  it('offline: says it couldn’t reach OpenAI and offers to continue without checking', async () => {
    const core = fakeCore({ check: { kind: 'unreachable', reason: 'could not connect' } });
    render(<App />);
    await userEvent.type(await screen.findByLabelText('Your name'), 'Alex');
    await userEvent.type(screen.getByLabelText('OpenAI API key'), FAKE);
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Couldn’t reach OpenAI (could not connect)');
    await userEvent.click(screen.getByRole('button', { name: 'Continue without checking' }));
    await screen.findByRole('heading', { name: 'Start a session' });
    expect(core.last('first_run')).toMatchObject({ skipCheck: true });
  });

  it('asks for the name and the key before calling the core', async () => {
    const core = fakeCore();
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Continue' }));
    expect(screen.getByRole('alert')).toHaveTextContent('Enter your name.');
    await userEvent.type(screen.getByLabelText('Your name'), 'Alex');
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(screen.getByRole('alert')).toHaveTextContent('Paste your OpenAI API key.');
    expect(core.names()).not.toContain('first_run');
  });

  it('a résumé can be dropped anywhere on the window; a wrong type says so', async () => {
    fakeCore();
    render(<App />);
    await screen.findByLabelText('Your name');
    act(() => dropFiles(['C:\\x\\photo.png']));
    expect(await screen.findByRole('alert')).toHaveTextContent('photo.png isn’t a PDF, DOCX or TXT file.');
    act(() => dropFiles(['C:\\x\\cv.docx']));
    await waitFor(() => expect(screen.getByRole('button', { name: /Résumé: cv\.docx/ })).toBeInTheDocument());
  });

  it('a résumé that can’t be read doesn’t block setup', async () => {
    fakeCore({ failing: { 'C:\\scan.pdf': 'scan.pdf has no text to read — it looks like a scanned image.' } });
    render(<App />);
    await userEvent.type(await screen.findByLabelText('Your name'), 'Alex');
    act(() => dropFiles(['C:\\scan.pdf']));
    await userEvent.type(screen.getByLabelText('OpenAI API key'), FAKE);
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('looks like a scanned image. You’re set up anyway');
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await screen.findByRole('heading', { name: 'Start a session' });
  });
});
