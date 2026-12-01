// Home (offline: fake core, no network).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { fakeCore } from '../test/fakeCore';
import { dropFiles, resetFiles, willPick } from '../test/filesMock';
import { App } from './App';

vi.mock('./files', () => import('../test/filesMock'));

beforeEach(() => {
  resetFiles();
  window.history.replaceState(null, '', '#');
});

const interview = {
  kind: 'interview' as const,
  setup: { kind: 'interview' as const, mode: 'quick' as const, scenario: 'software_engineering' as const, custom_prompt: '', company: 'Acme', position: 'Backend Engineer', job_description: 'Go', documents: [] },
  title: 'Acme · Backend Engineer',
};

describe('Home', () => {
  it('shows profiles, the Start card with the last session, documents and recent sessions', async () => {
    fakeCore({ profiles: ['Alex Morgan', 'Work meetings'], sessions: [interview] });
    render(<App />);
    const nav = await screen.findByRole('navigation', { name: 'Profiles' });
    expect(within(nav).getByText('Alex Morgan')).toBeInTheDocument();
    expect(within(nav).getByText('Work meetings')).toBeInTheDocument();
    expect(await screen.findByText('Last: Interview · Live · Acme, Backend Engineer')).toBeInTheDocument();
    const recent = screen.getByRole('region', { name: 'Recent sessions' });
    expect(within(recent).getByText('Acme · Backend Engineer')).toBeInTheDocument();
    expect(within(recent).getByText(/Interview · Live · yesterday · 41 min/)).toBeInTheDocument();
    // Resume works in M7: shown, not clickable yet.
    expect(within(recent).getByRole('button', { name: 'Resume' })).toBeDisabled();
    expect(screen.getByText('No documents yet. Add your résumé, notes or a job description.')).toBeInTheDocument();
  });

  it('the picker lists the five types in two groups, with Mock practice disabled', async () => {
    fakeCore({ profiles: ['Alex'] });
    render(<App />);
    const picker = await screen.findByRole('button', { name: 'Session type' });
    expect(picker).toHaveTextContent('Interview · Live');
    await userEvent.click(picker);
    const list = screen.getByRole('listbox', { name: 'Session type' });
    expect(within(list).getAllByRole('option').map((o) => o.textContent)).toEqual(['LiveSelected', 'Mock practiceComing later', 'Live coding', 'Meeting', 'Online assessment']);
    expect(within(list).getByText('Interview')).toBeInTheDocument();
    expect(within(list).getByText('Other')).toBeInTheDocument();
    const mock = within(list).getByRole('option', { name: /Mock practice/ });
    expect(mock).toHaveAttribute('aria-disabled', 'true');
    await userEvent.click(mock);
    expect(screen.getByRole('listbox')).toBeInTheDocument(); // still open, nothing chosen
    await userEvent.click(within(list).getByRole('option', { name: 'Meeting' }));
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect(await screen.findByRole('region', { name: 'Meeting' })).toBeInTheDocument();
  });

  it('new profile, rename, and delete with a confirmation', async () => {
    const core = fakeCore({ profiles: ['Alex Morgan'] });
    render(<App />);
    await screen.findByRole('navigation', { name: 'Profiles' });
    // The only profile can't be deleted: no delete button.
    expect(screen.queryByRole('button', { name: 'Delete Alex Morgan' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'New profile' }));
    await userEvent.type(screen.getByLabelText('New profile name'), 'Work meetings{Enter}');
    await waitFor(() => expect(core.state.profiles.map((p) => p.name)).toEqual(['Alex Morgan', 'Work meetings']));
    // The new profile is active.
    expect(await screen.findByRole('button', { name: 'Rename Work meetings' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Rename Work meetings' }));
    const input = screen.getByLabelText('Rename Work meetings');
    await userEvent.clear(input);
    await userEvent.type(input, 'Work{Enter}');
    await waitFor(() => expect(core.state.profiles[1].name).toBe('Work'));
    await userEvent.click(await screen.findByRole('button', { name: 'Delete Work' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Delete Work?' });
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(core.state.profiles).toHaveLength(2);
    await userEvent.click(screen.getByRole('button', { name: 'Delete Work' }));
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Delete profile' }));
    await waitFor(() => expect(core.state.profiles.map((p) => p.name)).toEqual(['Alex Morgan']));
  });

  it('documents: Add (browse), drop anywhere, rename, remove; a bad file gets one sentence', async () => {
    const core = fakeCore({ profiles: ['Alex'], failing: { 'C:\\big.pdf': 'big.pdf is 25 MB; the limit is 20 MB.' } });
    render(<App />);
    const docs = await screen.findByRole('region', { name: 'Documents' });
    willPick('C:\\docs\\résumé 2026.pdf', 'C:\\big.pdf');
    await userEvent.click(within(docs).getByRole('button', { name: 'Add' }));
    expect(await within(docs).findByText('résumé 2026')).toBeInTheDocument();
    expect(await screen.findByRole('status')).toHaveTextContent('big.pdf is 25 MB; the limit is 20 MB.');
    await userEvent.click(screen.getByRole('button', { name: 'OK' }));

    act(() => dropFiles(['C:\\notes\\payments notes.txt', 'C:\\jd.docx'], 600, 600));
    expect(await within(docs).findByText('payments notes')).toBeInTheDocument();
    expect(within(docs).getByText('jd')).toBeInTheDocument();
    expect(core.last('docs_add')).toMatchObject({ paths: ['C:\\notes\\payments notes.txt', 'C:\\jd.docx'] });
    // The profile's count follows.
    await waitFor(() => expect(within(screen.getByRole('navigation')).getByText('3 documents')).toBeInTheDocument());

    await userEvent.click(within(docs).getByRole('button', { name: 'Rename jd' }));
    const input = within(docs).getByLabelText('New name for jd');
    await userEvent.clear(input);
    await userEvent.type(input, 'Job description{Enter}');
    expect(await within(docs).findByText('Job description')).toBeInTheDocument();
    await userEvent.click(within(docs).getByRole('button', { name: 'Remove payments notes' }));
    await waitFor(() => expect(within(docs).queryByText('payments notes')).toBeNull());
  });

  it('switching profile shows that profile’s documents', async () => {
    const core = fakeCore({ profiles: ['Alex', 'Work'] });
    render(<App />);
    const docs = await screen.findByRole('region', { name: 'Documents' });
    willPick('C:\\cv.pdf');
    await userEvent.click(within(docs).getByRole('button', { name: 'Add' }));
    await within(docs).findByText('cv');
    await userEvent.click(within(screen.getByRole('navigation')).getByText('Work'));
    await waitFor(() => expect(within(screen.getByRole('region', { name: 'Documents' })).queryByText('cv')).toBeNull());
    expect(core.last('profile_select')).toEqual({ id: core.state.profiles[1].id });
  });

  it('a running session shows a banner; ending it returns everything to idle', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    render(<App />);
    await screen.findByRole('heading', { name: 'Start a session' });
    await act(() => emit('session://started', { id: 1, kind: 'meeting', label: 'Meeting', title: 'Meeting', started_at: 0, show_card: false, shortcuts: [] }));
    expect(await screen.findByRole('status')).toHaveTextContent('Meeting is running');
    expect(screen.getByRole('button', { name: 'Continue' })).toBeDisabled();
    await userEvent.click(screen.getByRole('button', { name: 'End session' }));
    expect(core.names()).toContain('session_end');
    await act(() => emit('session://ended', null));
    await waitFor(() => expect(screen.queryByText(/is running/)).toBeNull());
    expect(screen.getByRole('button', { name: 'Continue' })).toBeEnabled();
  });

  it('after a session ends, the recent list shows it with its length', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    window.history.replaceState(null, '', '#/setup/meeting');
    render(<App />);
    await userEvent.click(await screen.findByRole('button', { name: 'Start meeting' }));
    const recent = await screen.findByRole('region', { name: 'Recent sessions' });
    expect(await within(recent).findByText('Meeting · today')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'End session' }));
    await act(() => emit('session://ended', null));
    expect(await within(recent).findByText('Meeting · today · 2 min')).toBeInTheDocument();
    expect(core.state.live).toBeNull();
  });
});
