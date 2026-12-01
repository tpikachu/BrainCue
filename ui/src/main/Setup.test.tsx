// The setup sheet (offline: fake core, no network).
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

const last = {
  kind: 'interview' as const,
  setup: {
    kind: 'interview' as const,
    mode: 'quick' as const,
    scenario: 'software_engineering' as const,
    custom_prompt: '',
    company: 'Acme',
    position: 'Backend Engineer',
    job_description: 'We’re hiring a Backend Engineer to own our payments platform.',
    documents: [] as number[],
  },
  title: 'Acme · Backend Engineer',
};

async function openSheet(kind: string) {
  window.history.replaceState(null, '', `#/setup/${kind}`);
  render(<App />);
}

describe('setup sheet', () => {
  it('interview: prefilled from the last interview; every field is there', async () => {
    fakeCore({ profiles: ['Alex Morgan'], sessions: [last] });
    await openSheet('interview');
    expect(await screen.findByDisplayValue('Acme')).toBeInTheDocument();
    expect(screen.getByLabelText('Position')).toHaveValue('Backend Engineer');
    expect(screen.getByRole('button', { name: 'Scenario' })).toHaveTextContent('Software engineering');
    expect(screen.getByText(/lead with the decision and its trade-off/)).toBeInTheDocument();
    expect(screen.getByText('61 / 8,000')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Quick setup' })).toHaveAttribute('aria-pressed', 'true');
    // Breadcrumb: profile / type.
    expect(screen.getByRole('button', { name: 'Alex Morgan' })).toBeInTheDocument();
    expect(screen.getByText('Interview · Live')).toBeInTheDocument();
    // Placeholders: audio rows with meters but no levels; prepared answers.
    const audio = screen.getByRole('region', { name: 'Audio' });
    expect(within(audio).getByText('Interviewer')).toBeInTheDocument();
    expect(within(audio).getByRole('meter', { name: 'You level' })).not.toHaveAttribute('aria-valuenow');
    expect(screen.getByTestId('prepared')).toHaveTextContent('Preparing answers to likely questions');
  });

  it('all eight scenarios, and Custom prompt instead of a scenario', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    await openSheet('interview');
    await userEvent.click(await screen.findByRole('button', { name: 'Scenario' }));
    expect(within(screen.getByRole('listbox', { name: 'Scenario' })).getAllByRole('option').map((o) => o.textContent?.replace('Selected', ''))).toEqual([
      'General',
      'Software engineering',
      'System design',
      'Product or project manager',
      'Consultant',
      'Cyber security',
      'Data science',
      'Cloud engineering',
    ]);
    await userEvent.click(screen.getByRole('option', { name: 'System design' }));
    await userEvent.click(screen.getByRole('button', { name: 'Custom prompt' }));
    await userEvent.type(screen.getByLabelText(/Custom prompt/), 'Short and direct.');
    await userEvent.click(screen.getByRole('button', { name: 'Start interview' }));
    await waitFor(() => expect(core.names()).toContain('session_start'));
    expect(core.last('session_start')).toMatchObject({ setup: { kind: 'interview', mode: 'custom', scenario: 'system_design', custom_prompt: 'Short and direct.' } });
  });

  it('documents: the résumé is ticked; upload another adds and ticks it; drop adds too', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    const cvId = 100;
    core.state.docs.push({ id: cvId, profile_id: core.state.profiles[0].id, name: 'Backend résumé', kind: 'pdf', bytes: 1, chars: 1, truncated: false, is_resume: true });
    core.state.profiles[0].resume_doc_id = cvId;
    await openSheet('interview');
    const docs = await screen.findByRole('region', { name: 'Documents' });
    expect(within(docs).getByRole('checkbox', { name: /Backend résumé/ })).toBeChecked();
    willPick('C:\\notes.txt');
    await userEvent.click(within(docs).getByRole('button', { name: 'Upload another file' }));
    expect(await within(docs).findByRole('checkbox', { name: /notes/ })).toBeChecked();
    act(() => dropFiles(['C:\\agenda.docx'], 900, 300));
    expect(await within(docs).findByRole('checkbox', { name: /agenda/ })).toBeChecked();
    await userEvent.click(within(docs).getByRole('checkbox', { name: /Backend résumé/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Start interview' }));
    await waitFor(() => expect(core.names()).toContain('session_start'));
    const sent = core.last('session_start') as { setup: { documents: number[] } };
    expect(sent.setup.documents).not.toContain(cvId);
    expect(sent.setup.documents).toHaveLength(2);
  });

  it('a file dropped on the job description fills it; one that fails says why', async () => {
    fakeCore({ profiles: ['Alex'], failing: { 'C:\\scan.pdf': 'scan.pdf has no text to read — it looks like a scanned image.' } });
    await openSheet('interview');
    const jd = await screen.findByLabelText(/Job description/);
    const spy = vi.spyOn(document, 'elementFromPoint').mockReturnValue(jd);
    act(() => dropFiles(['C:\\Backend JD.pdf'], 300, 500));
    await waitFor(() => expect(jd).toHaveValue('Text of Backend JD'));
    act(() => dropFiles(['C:\\scan.pdf'], 300, 500));
    expect(await screen.findByRole('status')).toHaveTextContent('looks like a scanned image');
    spy.mockRestore();
  });

  it('Start creates the session and goes back to Home with the session running', async () => {
    const core = fakeCore({ profiles: ['Alex'], sessions: [last] });
    await openSheet('interview');
    await screen.findByDisplayValue('Acme');
    await userEvent.click(screen.getByRole('button', { name: 'Start interview' }));
    expect(await screen.findByText(/is running/)).toBeInTheDocument();
    expect(core.last('session_start')).toMatchObject({ profileId: core.state.profiles[0].id, setup: last.setup });
  });

  it('meeting: an optional title and documents, with audio', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    await openSheet('meeting');
    await userEvent.type(await screen.findByLabelText(/Title/), 'Weekly sync');
    expect(screen.getByRole('region', { name: 'Audio' })).toHaveTextContent('Others');
    await userEvent.click(screen.getByRole('button', { name: 'Start meeting' }));
    await waitFor(() => expect(core.last('session_start')).toMatchObject({ setup: { kind: 'meeting', title: 'Weekly sync', documents: [] } }));
  });

  it('live coding: a language and optional documents', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    await openSheet('coding');
    await userEvent.click(await screen.findByRole('button', { name: 'Language' }));
    await userEvent.click(screen.getByRole('option', { name: 'Go' }));
    expect(screen.getByRole('region', { name: 'Documents' })).toHaveTextContent('Documents (optional)');
    await userEvent.click(screen.getByRole('button', { name: 'Start live coding' }));
    await waitFor(() => expect(core.last('session_start')).toMatchObject({ setup: { kind: 'coding', language: 'Go' } }));
  });

  it('online assessment: the language only, no audio, no documents', async () => {
    const core = fakeCore({ profiles: ['Alex'] });
    await openSheet('assessment');
    expect(await screen.findByRole('region', { name: 'Online assessment' })).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Audio' })).toBeNull();
    expect(screen.queryByRole('region', { name: 'Documents' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Start assessment' }));
    await waitFor(() => expect(core.last('session_start')).toMatchObject({ setup: { kind: 'assessment', language: 'Python' } }));
  });

  it('the breadcrumb goes back to Home', async () => {
    fakeCore({ profiles: ['Alex'] });
    await openSheet('meeting');
    await userEvent.click(await screen.findByRole('button', { name: 'Alex' }));
    expect(await screen.findByRole('heading', { name: 'Start a session' })).toBeInTheDocument();
  });
});

describe('prepared answers on the sheet', () => {
  it('start once the inputs are still, show progress, and restart only when they change', async () => {
    const core = fakeCore({ profiles: ['Alex'], sessions: [last] });
    await openSheet('interview');
    await screen.findByDisplayValue('Acme');
    await waitFor(() => expect(core.names()).toContain('prepare_start'), { timeout: 3000 });
    expect(core.calls.filter((c) => c.cmd === 'prepare_start')).toHaveLength(1);
    const key = 'set-' + JSON.stringify(last.setup).length;
    await act(() => emit('prepare://progress', { key, ready: 18, planned: 30, status: 'generating' }));
    expect(screen.getByTestId('prepared')).toHaveTextContent('18 of 30 ready. You can start now.');
    // Progress for another set (an older sheet) is ignored.
    await act(() => emit('prepare://progress', { key: 'other', ready: 2, planned: 30, status: 'generating' }));
    expect(screen.getByTestId('prepared')).toHaveTextContent('18 of 30 ready');
    // Typing changes the inputs: one more start, after the pause.
    await userEvent.type(screen.getByLabelText('Company'), 'X');
    await waitFor(() => expect(core.calls.filter((c) => c.cmd === 'prepare_start')).toHaveLength(2), { timeout: 3000 });
  });

  it('say so without a key, and stop when the sheet is left without starting', async () => {
    const core = fakeCore({ profiles: ['Alex'], prepare: { status: 'no_key', ready: 0, planned: 30 } });
    const { unmount } = await openSheetR('interview');
    await waitFor(() => expect(screen.getByTestId('prepared')).toHaveTextContent('Add your OpenAI key in Settings'), { timeout: 3000 });
    unmount();
    expect(core.names()).toContain('prepare_stop');
  });

  it('keep generating after Start (no stop)', async () => {
    const core = fakeCore({ profiles: ['Alex'], sessions: [last] });
    await openSheet('interview');
    await waitFor(() => expect(core.names()).toContain('prepare_start'), { timeout: 3000 });
    await userEvent.click(screen.getByRole('button', { name: 'Start interview' }));
    await screen.findByText(/is running/);
    expect(core.names()).not.toContain('prepare_stop');
  });

  it('the scenario description is the core’s prompt copy', async () => {
    fakeCore({ profiles: ['Alex'], sessions: [last] });
    await openSheet('interview');
    expect(await screen.findByText(/lead with the decision and its trade-off/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Scenario' }));
    await userEvent.click(screen.getByRole('option', { name: 'Data science' }));
    expect(screen.getByText(/The business goal behind the question/)).toBeInTheDocument();
  });
});

async function openSheetR(kind: string) {
  window.history.replaceState(null, '', `#/setup/${kind}`);
  return render(<App />);
}
